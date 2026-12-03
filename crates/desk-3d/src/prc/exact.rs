// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The exact geometry of PRC (B-096): bodies of faces on surfaces, which
//! Desk lays into triangles itself, as a PDF viewer does when a file
//! holds no tessellation of them.
//!
//! The geometry section of a file structure holds topological contexts,
//! each with its bodies. A body of B-rep data holds connexes of shells of
//! faces; a compressed one holds faces on Bézier patches whose control
//! points are written as differences. Each face lies on a surface: a
//! NURBS, a sphere, a cylinder, a cone, a torus or a ruled surface between
//! two curves, each placed by its own transformation and parameterized
//! over its domain. The extra geometry section gives the faces their
//! styles.
//!
//! What is read is what the writers of PRC for PDF write, such as
//! Asymptote: faces with no loops, drawn over their whole domain. A face
//! trimmed by loops, a surface of a kind not listed, or a pointer to an
//! entity stored before leaves its body out, as the standard that tells
//! them apart is not at hand.

use std::f64::consts::PI;

use super::{Face, Reader, Tess};
use crate::{Error, Result, limits, malformed};

const CRV_NURBS: u32 = 13;
const CRV_CIRCLE: u32 = 14;
const CRV_POLYLINE: u32 = 25;
const SURF_NURBS: u32 = 80;
const SURF_CONE: u32 = 81;
const SURF_CYLINDER: u32 = 82;
const SURF_RULED: u32 = 87;
const SURF_SPHERE: u32 = 88;
const SURF_TORUS: u32 = 92;
const TOPO_CONTEXT: u32 = 141;
const TOPO_FACE: u32 = 149;
const TOPO_SHELL: u32 = 150;
const TOPO_CONNEX: u32 = 151;
const TOPO_BREP_DATA: u32 = 154;
const TOPO_BREP_DATA_COMPRESSED: u32 = 156;
const GEOMETRY: u32 = 306;
const EXTRA_GEOMETRY: u32 = 307;

/// The kind of a compressed face on a NURBS surface.
const COMPRESSED_NURBS: u32 = 13;

/// The transformations of a surface or a curve, by the bits of their
/// behaviour.
const TRANSLATE: u8 = 0x01;
const ROTATE: u8 = 0x02;
const MIRROR: u8 = 0x04;
const SCALE: u8 = 0x08;

/// The most faces of a body, and the most control points of a surface or
/// a curve.
const FACES: usize = 1_000_000;
const CONTROL_POINTS: usize = 1_000_000;
/// The control points, knots and faces of a whole geometry section, a
/// face counted as eight: each holds its surface besides its points.
pub(super) const SECTION_POINTS: usize = 4_000_000;
/// The work of laying the bodies of a model into triangles: a point of
/// a face of a NURBS surface counts as the control points it blends.
pub(super) const WORK: usize = 200_000_000;

/// The highest degree of a spline that is read; CAD programs write
/// degrees below ten.
const MAX_DEGREE: usize = 31;

/// The most steps along each side of a face as it is laid out.
const STEPS: usize = 64;

type Point = [f64; 3];

/// Where a surface or a curve lies: its origin, its axes and its scale.
#[derive(Clone, Copy, Debug)]
struct Place {
    origin: Point,
    axes: [Point; 3],
    scale: f64,
}

impl Place {
    const IDENTITY: Self = Self {
        origin: [0.0; 3],
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        scale: 1.0,
    };

    fn apply(&self, p: Point) -> Point {
        let mut out = self.origin;
        for (axis, c) in self.axes.iter().zip(p) {
            for (o, a) in out.iter_mut().zip(axis) {
                *o += self.scale * c * a;
            }
        }
        out
    }
}

/// How the parameters of a face become those of its surface.
#[derive(Clone, Copy, Debug)]
struct Uv {
    swap: bool,
    /// The least and the greatest u and v.
    domain: [f64; 4],
    u: (f64, f64),
    v: (f64, f64),
}

impl Uv {
    fn map(&self, u: f64, v: f64) -> (f64, f64) {
        let (u, v) = (self.u.0 * u + self.u.1, self.v.0 * v + self.v.1);
        if self.swap { (v, u) } else { (u, v) }
    }
}

/// A B-spline, rational or not, of control points with their weights.
#[derive(Clone, Debug)]
struct Spline {
    degree: usize,
    knots: Vec<f64>,
    /// The points by their weights, and the weights.
    points: Vec<[f64; 4]>,
}

impl Spline {
    /// The span of the knots that holds `t`, within the domain.
    fn span(&self, t: f64) -> usize {
        span(self.degree, &self.knots, self.points.len(), t)
    }

    /// The point at `t`, still by weight.
    fn at(&self, t: f64) -> [f64; 4] {
        let (p, k) = (self.degree, self.span(t));
        let local = (0..=p)
            .map(|j| {
                self.points
                    .get((k + j).wrapping_sub(p))
                    .copied()
                    .unwrap_or([0.0; 4])
            })
            .collect();
        blend(p, &self.knots, k, local, t)
    }

    /// The domain of the parameter.
    fn domain(&self) -> (f64, f64) {
        let lo = self.knots.get(self.degree).copied().unwrap_or(0.0);
        let hi = self.knots.get(self.points.len()).copied().unwrap_or(lo);
        (lo, hi)
    }

    /// The spans of the knots within `lo..hi`, at least one.
    fn spans(&self, lo: f64, hi: f64) -> usize {
        let inner = self
            .knots
            .windows(2)
            .filter(|w| matches!(w, [a, b] if b > a && *b > lo.min(hi) && *a < lo.max(hi)))
            .count();
        inner.max(1)
    }
}

/// A NURBS surface, its control points by rows of u.
#[derive(Clone, Debug)]
struct Patch {
    /// The degree and the knots of u, with all the control points.
    u: Spline,
    u_count: usize,
    /// The degree and the knots of v, with no points of their own.
    v_degree: usize,
    v_knots: Vec<f64>,
    v_count: usize,
}

impl Patch {
    fn at(&self, u: f64, v: f64) -> Point {
        // The rows of u that bear on the point, each at v, then the
        // column they make at u.
        let (du, dv) = (self.u.degree, self.v_degree);
        let ku = span(du, &self.u.knots, self.u_count, u);
        let kv = span(dv, &self.v_knots, self.v_count, v);
        let column = (0..=du)
            .map(|j| {
                let row = (ku + j).wrapping_sub(du);
                let local = (0..=dv)
                    .map(|i| {
                        let at = row
                            .checked_mul(self.v_count)
                            .and_then(|r| r.checked_add((kv + i).wrapping_sub(dv)));
                        at.and_then(|at| self.u.points.get(at))
                            .copied()
                            .unwrap_or([0.0; 4])
                    })
                    .collect();
                blend(dv, &self.v_knots, kv, local, v)
            })
            .collect();
        let [x, y, z, w] = blend(du, &self.u.knots, ku, column, u);
        if w != 0.0 {
            [x / w, y / w, z / w]
        } else {
            [f64::NAN; 3]
        }
    }

    fn u_spline(&self) -> Spline {
        Spline {
            degree: self.u.degree,
            knots: self.u.knots.clone(),
            points: vec![[0.0; 4]; self.u_count],
        }
    }

    fn v_spline(&self) -> Spline {
        Spline {
            degree: self.v_degree,
            knots: self.v_knots.clone(),
            points: vec![[0.0; 4]; self.v_count],
        }
    }
}

/// A curve that a ruled surface takes.
#[derive(Clone, Debug)]
enum Curve {
    Circle {
        place: Place,
        param: (f64, f64),
        radius: f64,
    },
    Line {
        place: Place,
        param: (f64, f64),
        points: Vec<Point>,
    },
    Nurbs(Spline),
}

impl Curve {
    fn at(&self, t: f64) -> Point {
        match self {
            Self::Circle {
                place,
                param,
                radius,
            } => {
                let t = param.0 * t + param.1;
                place.apply([radius * t.cos(), radius * t.sin(), 0.0])
            }
            Self::Line {
                place,
                param,
                points,
            } => {
                let t = param.0 * t + param.1;
                let last = points.len().saturating_sub(1);
                let i = (t.floor().max(0.0) as usize).min(last.saturating_sub(1));
                let f = (t - i as f64).clamp(0.0, 1.0);
                let a = points.get(i).copied().unwrap_or([0.0; 3]);
                let b = points.get(i + 1).copied().unwrap_or(a);
                place.apply(lerp(a, b, f))
            }
            Self::Nurbs(spline) => {
                let [x, y, z, w] = spline.at(t);
                if w != 0.0 {
                    [x / w, y / w, z / w]
                } else {
                    [f64::NAN; 3]
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Kind {
    Nurbs(Patch),
    Sphere(f64),
    Cylinder(f64),
    Cone { radius: f64, angle: f64 },
    Torus { major: f64, minor: f64 },
    Ruled(Box<Curve>, Box<Curve>),
}

#[derive(Clone, Debug)]
struct Surface {
    kind: Kind,
    place: Place,
    uv: Option<Uv>,
}

impl Surface {
    /// The point at the parameters of a face.
    fn at(&self, u: f64, v: f64) -> Point {
        let (u, v) = self.uv.map_or((u, v), |uv| uv.map(u, v));
        let p = match &self.kind {
            Kind::Nurbs(patch) => return patch.at(u, v),
            Kind::Sphere(r) => [r * v.cos() * u.cos(), r * v.cos() * u.sin(), r * v.sin()],
            Kind::Cylinder(r) => [r * u.cos(), r * u.sin(), v],
            Kind::Cone { radius, angle } => {
                let r = radius + v * angle.tan();
                [r * u.cos(), r * u.sin(), v]
            }
            Kind::Torus { major, minor } => {
                let r = major + minor * v.cos();
                [r * u.cos(), r * u.sin(), minor * v.sin()]
            }
            Kind::Ruled(first, second) => {
                let (a, b) = (first.at(v), second.at(v));
                lerp(a, b, u)
            }
        };
        self.place.apply(p)
    }

    /// The domain of the parameters of a face on it: the least and the
    /// greatest u and v.
    fn domain(&self) -> [f64; 4] {
        match (&self.kind, &self.uv) {
            (_, Some(uv)) => uv.domain,
            (Kind::Nurbs(patch), None) => {
                let (u0, u1) = patch.u_spline().domain();
                let (v0, v1) = patch.v_spline().domain();
                [u0, v0, u1, v1]
            }
            (_, None) => [0.0, 0.0, 1.0, 1.0],
        }
    }

    /// How many steps each parameter takes over a domain.
    fn steps(&self, domain: [f64; 4]) -> (usize, usize) {
        // The steps are worked out on the parameters of the surface, and
        // given back to those of the face, which may be swapped.
        let [u0, v0, u1, v1] = domain;
        let ((u0, v0), (u1, v1)) = match &self.uv {
            Some(uv) => (uv.map(u0, v0), uv.map(u1, v1)),
            None => ((u0, v0), (u1, v1)),
        };
        // An angle takes a step each sixteenth of a half turn.
        let angle = |lo: f64, hi: f64| ((hi - lo).abs() / (PI / 16.0)).ceil() as usize;
        let (u, v) = match &self.kind {
            Kind::Nurbs(patch) => {
                let per = |degree: usize| if degree > 1 { 8 } else { 1 };
                (
                    patch.u_spline().spans(u0, u1) * per(patch.u.degree),
                    patch.v_spline().spans(v0, v1) * per(patch.v_degree),
                )
            }
            Kind::Sphere(_) | Kind::Torus { .. } => (angle(u0, u1), angle(v0, v1)),
            Kind::Cylinder(_) | Kind::Cone { .. } => (angle(u0, u1), 1),
            Kind::Ruled(first, second) => {
                let round = |c: &Curve| matches!(c, Curve::Circle { .. } | Curve::Nurbs(_));
                let v = if round(first) || round(second) {
                    angle(v0, v1).max(16)
                } else {
                    16
                };
                (1, v)
            }
        };
        let (u, v) = if self.uv.is_some_and(|uv| uv.swap) {
            (v, u)
        } else {
            (u, v)
        };
        (u.clamp(1, STEPS), v.clamp(1, STEPS))
    }

    /// The work of a point of a face: the control points a NURBS blends.
    fn cost(&self) -> usize {
        let curve = |c: &Curve| match c {
            Curve::Nurbs(spline) => spline.degree + 1,
            _ => 1,
        };
        match &self.kind {
            Kind::Nurbs(patch) => (patch.u.degree + 1) * (patch.v_degree + 1),
            Kind::Ruled(first, second) => curve(first) + curve(second),
            _ => 1,
        }
    }
}

/// A face of a body: its surface, its domain, and whether it faces as
/// its surface does.
#[derive(Clone, Debug)]
pub(super) struct ExactFace {
    surface: Surface,
    domain: Option<[f64; 4]>,
    forward: bool,
    /// The scale of its context.
    scale: f64,
}

/// The faces of a body, or none when it holds what is not read.
pub(super) type Body = Option<Vec<ExactFace>>;

impl Reader<'_> {
    /// Takes `n` from what a geometry section may hold.
    fn charge(&mut self, n: usize) -> Result<()> {
        self.budget = self.budget.checked_sub(n).ok_or(Error::TooLarge)?;
        Ok(())
    }

    /// The base of a topological or geometrical entity: its attributes,
    /// its name and its identifier, when it has them.
    fn topology_base(&mut self) -> Result<()> {
        if self.bits.bit()? {
            self.attributes()?;
            if !self.bits.bit()? {
                self.bits.string()?;
            }
            self.bits.uint()?;
        }
        Ok(())
    }

    /// The type of an entity written in its place, or none for none; an
    /// entity stored before is not read.
    fn pointer(&mut self) -> Result<Option<u32>> {
        if self.bits.bit()? {
            return Err(malformed("a PRC entity stored before, which is not read"));
        }
        match self.bits.uint()? {
            0 => Ok(None),
            kind => Ok(Some(kind)),
        }
    }

    fn double2(&mut self) -> Result<[f64; 2]> {
        Ok([self.bits.double()?, self.bits.double()?])
    }

    fn place(&mut self, two: bool) -> Result<Place> {
        let mut place = Place::IDENTITY;
        if !self.bits.bit()? {
            return Ok(place);
        }
        let behaviour = self.bits.char()?;
        if behaviour & !(TRANSLATE | ROTATE | MIRROR | SCALE) != 0 {
            return Err(malformed("a PRC transformation of a kind not read"));
        }
        let vector = |r: &mut Self| -> Result<Point> {
            if two {
                let [x, y] = r.double2()?;
                Ok([x, y, 0.0])
            } else {
                r.vector()
            }
        };
        if behaviour & TRANSLATE != 0 {
            place.origin = vector(self)?;
        }
        if behaviour & ROTATE != 0 {
            let x = vector(self)?;
            let y = vector(self)?;
            let mut z = cross(x, y);
            if behaviour & MIRROR != 0 {
                z = z.map(|c| -c);
            }
            place.axes = [x, y, z];
        }
        if behaviour & SCALE != 0 {
            place.scale = self.bits.double()?;
        }
        Ok(place)
    }

    fn uv(&mut self) -> Result<Uv> {
        let swap = self.bits.bit()?;
        let [u0, v0] = self.double2()?;
        let [u1, v1] = self.double2()?;
        let ua = self.bits.double()?;
        let va = self.bits.double()?;
        let ub = self.bits.double()?;
        let vb = self.bits.double()?;
        Ok(Uv {
            swap,
            domain: [u0, v0, u1, v1],
            u: (ua, ub),
            v: (va, vb),
        })
    }

    /// The content of a curve, and whether it is of three dimensions.
    fn curve_content(&mut self) -> Result<bool> {
        self.topology_base()?;
        self.bits.uint()?;
        self.bits.bit()
    }

    /// A parameterization of a curve: its interval, then how its
    /// parameter becomes the curve's.
    fn parameterization(&mut self) -> Result<(f64, f64)> {
        self.double2()?;
        Ok((self.bits.double()?, self.bits.double()?))
    }

    fn spline_knots(&mut self, count: usize) -> Result<Vec<f64>> {
        (0..count).map(|_| self.bits.double()).collect()
    }

    fn curve(&mut self, kind: u32) -> Result<Curve> {
        match kind {
            CRV_CIRCLE => {
                let three = self.curve_content()?;
                let place = self.place(!three)?;
                let param = self.parameterization()?;
                let radius = self.bits.double()?;
                Ok(Curve::Circle {
                    place,
                    param,
                    radius,
                })
            }
            CRV_POLYLINE => {
                let three = self.curve_content()?;
                let place = self.place(!three)?;
                let param = self.parameterization()?;
                let n = self.bits.count()?;
                self.charge(n)?;
                let points = (0..n)
                    .map(|_| {
                        if three {
                            self.vector()
                        } else {
                            self.double2().map(|[x, y]| [x, y, 0.0])
                        }
                    })
                    .collect::<Result<Vec<_>>>()?;
                if points.is_empty() {
                    return Err(malformed("a PRC polyline with no point"));
                }
                Ok(Curve::Line {
                    place,
                    param,
                    points,
                })
            }
            CRV_NURBS => {
                let three = self.curve_content()?;
                let rational = self.bits.bit()?;
                let degree = self.bits.uint()? as usize;
                let points = self.bits.uint()? as usize + 1;
                let knots = self.bits.uint()? as usize + 1;
                if points > CONTROL_POINTS
                    || knots != points + degree + 1
                    || degree == 0
                    || degree > MAX_DEGREE
                {
                    return Err(malformed("a PRC NURBS curve of no sound size"));
                }
                self.charge(points + knots)?;
                let points = (0..points)
                    .map(|_| {
                        let x = self.bits.double()?;
                        let y = self.bits.double()?;
                        let z = if three { self.bits.double()? } else { 0.0 };
                        let w = if rational { self.bits.double()? } else { 1.0 };
                        Ok([x, y, z, w])
                    })
                    .collect::<Result<Vec<_>>>()?;
                let knots = self.spline_knots(knots)?;
                self.bits.uint()?;
                self.bits.uint()?;
                Ok(Curve::Nurbs(Spline {
                    degree,
                    knots,
                    points,
                }))
            }
            _ => Err(malformed("a PRC curve of a kind not read")),
        }
    }

    fn pointer_curve(&mut self) -> Result<Curve> {
        match self.pointer()? {
            Some(kind) => self.curve(kind),
            None => Err(malformed("a PRC ruled surface with no curve")),
        }
    }

    fn surface(&mut self, kind: u32) -> Result<Surface> {
        self.topology_base()?;
        self.bits.uint()?; // how it extends
        if kind == SURF_NURBS {
            let rational = self.bits.bit()?;
            let du = self.bits.uint()? as usize;
            let dv = self.bits.uint()? as usize;
            let nu = self.bits.uint()? as usize + 1;
            let nv = self.bits.uint()? as usize + 1;
            let ku = self.bits.uint()? as usize + 1;
            let kv = self.bits.uint()? as usize + 1;
            if nu.saturating_mul(nv) > CONTROL_POINTS
                || ku != nu + du + 1
                || kv != nv + dv + 1
                || du == 0
                || dv == 0
                || du > MAX_DEGREE
                || dv > MAX_DEGREE
            {
                return Err(malformed("a PRC NURBS surface of no sound size"));
            }
            self.charge(nu * nv + ku + kv)?;
            let points = (0..nu * nv)
                .map(|_| {
                    let x = self.bits.double()?;
                    let y = self.bits.double()?;
                    let z = self.bits.double()?;
                    let w = if rational { self.bits.double()? } else { 1.0 };
                    Ok([x, y, z, w])
                })
                .collect::<Result<Vec<_>>>()?;
            let u_knots = self.spline_knots(ku)?;
            let v_knots = self.spline_knots(kv)?;
            self.bits.uint()?;
            self.bits.uint()?;
            return Ok(Surface {
                kind: Kind::Nurbs(Patch {
                    u: Spline {
                        degree: du,
                        knots: u_knots,
                        points,
                    },
                    u_count: nu,
                    v_degree: dv,
                    v_knots,
                    v_count: nv,
                }),
                place: Place::IDENTITY,
                uv: None,
            });
        }
        let place = self.place(false)?;
        let uv = Some(self.uv()?);
        let kind = match kind {
            SURF_SPHERE => Kind::Sphere(self.bits.double()?),
            SURF_CYLINDER => Kind::Cylinder(self.bits.double()?),
            SURF_CONE => Kind::Cone {
                radius: self.bits.double()?,
                angle: self.bits.double()?,
            },
            SURF_TORUS => Kind::Torus {
                major: self.bits.double()?,
                minor: self.bits.double()?,
            },
            SURF_RULED => {
                let first = self.pointer_curve()?;
                let second = self.pointer_curve()?;
                Kind::Ruled(Box::new(first), Box::new(second))
            }
            _ => return Err(malformed("a PRC surface of a kind not read")),
        };
        Ok(Surface { kind, place, uv })
    }

    fn face(&mut self, forward: bool) -> Result<ExactFace> {
        self.charge(8)?;
        self.topology_base()?;
        let surface = match self.pointer()? {
            Some(kind) => self.surface(kind)?,
            None => return Err(malformed("a PRC face with no surface")),
        };
        let domain = if self.bits.bit()? {
            let [u0, v0] = self.double2()?;
            let [u1, v1] = self.double2()?;
            Some([u0, v0, u1, v1])
        } else {
            None
        };
        if self.bits.bit()? {
            self.bits.double()?;
        }
        if self.bits.uint()? != 0 {
            return Err(malformed("a PRC face trimmed by loops, which is not read"));
        }
        self.bits.int()?;
        Ok(ExactFace {
            surface,
            domain,
            forward,
            scale: 1.0,
        })
    }

    fn shell(&mut self, faces: &mut Vec<ExactFace>) -> Result<()> {
        self.topology_base()?;
        self.bits.bit()?;
        let n = self.bits.count()?;
        for _ in 0..n {
            if self.pointer()? != Some(TOPO_FACE) {
                return Err(malformed("a PRC shell of something else than faces"));
            }
            // The orientation follows the face, and is set once the face
            // is read.
            let at = faces.len();
            faces.push(self.face(true)?);
            let orientation = self.bits.char()?;
            if let Some(face) = faces.get_mut(at) {
                face.forward = orientation != 0;
            }
            if faces.len() > FACES {
                return Err(Error::TooLarge);
            }
        }
        Ok(())
    }

    fn brep_data(&mut self) -> Result<Vec<ExactFace>> {
        self.topology_base()?;
        let behaviour = self.bits.char()?;
        let mut faces = Vec::new();
        let n = self.bits.count()?;
        for _ in 0..n {
            if self.pointer()? != Some(TOPO_CONNEX) {
                return Err(malformed("a PRC B-rep of something else than connexes"));
            }
            self.topology_base()?;
            let shells = self.bits.count()?;
            for _ in 0..shells {
                if self.pointer()? != Some(TOPO_SHELL) {
                    return Err(malformed("a PRC connex of something else than shells"));
                }
                self.shell(&mut faces)?;
            }
        }
        if behaviour != 0 {
            self.vector()?;
            self.vector()?;
        }
        Ok(faces)
    }

    /// A number of bits of five bits, then the number in them.
    fn sized(&mut self) -> Result<u32> {
        let n = self.bits.fixed(5)?;
        self.bits.fixed(n)
    }

    /// A body of compressed faces, each on a Bézier patch, as Asymptote
    /// and Acrobat 9 write them.
    fn compressed(&mut self) -> Result<Vec<ExactFace>> {
        self.topology_base()?;
        self.bits.char()?;
        let tolerance = self.bits.double()?;
        let reference = self.sized()?;
        if self.bits.fixed(reference)? != 0 || self.bits.fixed(reference)? != 0 {
            return Err(malformed("PRC iso vertices or edges, which are not read"));
        }
        if !self.bits.bit()? {
            return Err(malformed("a compressed PRC body of many shells"));
        }
        let n = if self.bits.bit()? {
            1
        } else {
            self.sized()? as usize
        };
        if n > self.bits.left() {
            return Err(malformed("more compressed PRC faces than the body holds"));
        }
        if n > FACES {
            return Err(Error::TooLarge);
        }
        let faces = (0..n)
            .map(|_| self.compressed_face(0.2 * tolerance))
            .collect::<Result<Vec<_>>>()?;
        for _ in 0..n {
            if self.bits.bit()? {
                return Err(malformed("a PRC iso face, which is not read"));
            }
        }
        for _ in 0..n {
            self.topology_base()?;
        }
        Ok(faces)
    }

    fn compressed_face(&mut self, tolerance: f64) -> Result<ExactFace> {
        if self.bits.bit()? || self.bits.fixed(4)? != COMPRESSED_NURBS {
            return Err(malformed("a compressed PRC face of a kind not read"));
        }
        let forward = self.bits.bit()?;
        if self.bits.bit()? {
            return Err(malformed("a compressed PRC face that is trimmed"));
        }
        let du = self.bits.fixed(5)? as usize;
        let dv = self.bits.fixed(5)? as usize;
        // The knots of each direction: the two ends, each as many times
        // as the patch is of degree and one, as these writers write them.
        for degree in [du, dv] {
            self.bits.fixed(16)?;
            let width = if degree == 0 {
                2
            } else {
                (degree as u32 + 2).next_power_of_two().trailing_zeros()
            };
            if self.bits.bit()?
                || self.bits.fixed(width)? as usize != degree + 1
                || !self.bits.bit()?
            {
                return Err(malformed("compressed PRC knots of a kind not read"));
            }
        }
        if du == 0 || dv == 0 || du > MAX_DEGREE || dv > MAX_DEGREE {
            return Err(malformed("a compressed PRC patch of no sound degree"));
        }
        self.bits.bit()?;
        self.bits.bit()?;
        let (nu, nv) = (du + 1, dv + 1);
        // The points twice, as read and with their weights, and the knots.
        self.charge(8 + 2 * nu * nv + 2 * (nu + nv))?;
        let iso = self.bits.fixed(20)? + 1;
        let rest = self.bits.fixed(20)? + 1;
        let mut p = vec![[0.0f64; 3]; nu * nv];
        let at = |p: &[Point], k: usize| p.get(k).copied().unwrap_or([0.0; 3]);
        let put = |p: &mut [Point], k: usize, v: Point| {
            if let Some(slot) = p.get_mut(k) {
                *slot = v;
            }
        };
        put(&mut p, 0, self.vector()?);
        let step = |r: &mut Self, bits: u32| -> Result<Point> {
            Ok([
                r.bits.signed(bits)? as f64 * tolerance,
                r.bits.signed(bits)? as f64 * tolerance,
                r.bits.signed(bits)? as f64 * tolerance,
            ])
        };
        for j in 1..nv {
            let d = step(self, iso)?;
            let next = add(at(&p, j - 1), d);
            put(&mut p, j, next);
        }
        for i in 1..nu {
            let d = step(self, iso)?;
            let next = add(at(&p, (i - 1) * nv), d);
            put(&mut p, i * nv, next);
        }
        for i in 1..nu {
            for j in 1..nv {
                let corner = at(&p, (i - 1) * nv + j - 1);
                let u = sub(at(&p, i * nv + j - 1), corner);
                let v = sub(at(&p, (i - 1) * nv + j), corner);
                let base = add(add(corner, u), v);
                let size =
                    |r: &mut Self| -> Result<f64> { Ok(r.bits.signed(rest)? as f64 * tolerance) };
                let far = match self.bits.fixed(2)? {
                    0 => base,
                    1 => {
                        let z = size(self)?;
                        add(base, scaled(unit(cross(u, v)), z))
                    }
                    2 => {
                        let x = size(self)?;
                        let y = size(self)?;
                        let ue = unit(u);
                        let ne = unit(cross(u, v));
                        add(add(base, scaled(ue, x)), scaled(cross(ne, ue), y))
                    }
                    _ => add(base, step(self, rest)?),
                };
                put(&mut p, i * nv + j, far);
            }
        }
        // Each parameter of the patch runs from 0 to 1; a rational patch
        // is not read.
        if !self.bits.bit()? || !self.bits.bit()? || self.bits.bit()? {
            return Err(malformed("a compressed PRC patch of a kind not read"));
        }
        let ends = |degree: usize| {
            let mut k = vec![0.0; degree + 1];
            k.extend(vec![1.0; degree + 1]);
            k
        };
        Ok(ExactFace {
            surface: Surface {
                kind: Kind::Nurbs(Patch {
                    u: Spline {
                        degree: du,
                        knots: ends(du),
                        points: p.into_iter().map(|[x, y, z]| [x, y, z, 1.0]).collect(),
                    },
                    u_count: nu,
                    v_degree: dv,
                    v_knots: ends(dv),
                    v_count: nv,
                }),
                place: Place::IDENTITY,
                uv: None,
            },
            domain: None,
            forward,
            scale: 1.0,
        })
    }

    /// The geometry section: the bodies of each context.
    pub(super) fn geometry(&mut self) -> Result<Vec<Vec<Body>>> {
        self.expect(GEOMETRY)?;
        self.base(false)?;
        let n = self.bits.count()?;
        let mut contexts = Vec::with_capacity(n.min(1024));
        for _ in 0..n {
            self.expect(TOPO_CONTEXT)?;
            self.base(false)?;
            self.bits.char()?;
            self.bits.double()?; // granularity
            self.bits.double()?; // tolerance
            if self.bits.bit()? {
                self.bits.double()?; // the smallest thickness of a face
            }
            let scale = if self.bits.bit()? {
                self.bits.double()?
            } else {
                1.0
            };
            let bodies = self.bits.count()?;
            let mut out = Vec::with_capacity(bodies.min(1024));
            for _ in 0..bodies {
                // What cannot be read ends the context, as the bodies
                // after it cannot be found.
                let body = match self.bits.uint()? {
                    TOPO_BREP_DATA => self.brep_data(),
                    TOPO_BREP_DATA_COMPRESSED => self.compressed(),
                    _ => Err(malformed("a PRC body of a kind not read")),
                };
                match body {
                    Ok(mut faces) => {
                        for face in &mut faces {
                            face.scale = scale;
                        }
                        out.push(Some(faces));
                    }
                    // A body larger than what is left ends the section:
                    // the bodies read are drawn, and the rest left out.
                    Err(Error::TooLarge) => {
                        out.push(None);
                        contexts.push(out);
                        return Ok(contexts);
                    }
                    Err(_) => {
                        out.push(None);
                        break;
                    }
                }
            }
            let complete = out.len() == bodies && out.last().is_none_or(Option::is_some);
            contexts.push(out);
            if !complete {
                break;
            }
        }
        Ok(contexts)
    }

    /// The extra geometry section: the style of each face of each
    /// context, in the order of its bodies and their faces, no more than
    /// `faces` of each context has.
    pub(super) fn face_styles(&mut self, faces: &[usize]) -> Result<Vec<Vec<Option<usize>>>> {
        self.expect(EXTRA_GEOMETRY)?;
        self.base(false)?;
        let n = self.bits.count()?;
        let mut contexts = Vec::with_capacity(n.min(faces.len()));
        for context in 0..n {
            let most = faces.get(context).copied().unwrap_or(0);
            // A face written as the current graphics takes that of its
            // context, which starts with none (as Asymptote writes it).
            self.graphics = super::Graphics { style: None };
            let bodies = self.bits.count()?;
            for _ in 0..bodies {
                if self.bits.uint()? == TOPO_BREP_DATA_COMPRESSED {
                    self.bits.double()?;
                }
            }
            let mut styles = Vec::new();
            let kinds = self.bits.count()?;
            for _ in 0..kinds {
                let kind = self.bits.uint()?;
                let elements = self.bits.count()?;
                for _ in 0..elements {
                    let style = if self.bits.bit()? {
                        self.graphics()?.style
                    } else {
                        None
                    };
                    if kind == TOPO_FACE && styles.len() < most {
                        styles.push(style);
                    }
                }
            }
            contexts.push(styles);
        }
        Ok(contexts)
    }
}

/// The triangles of the faces of a body, each in the style the extra
/// geometry gives it: `styles` starts at the first face of the body.
/// Each point taken from a surface is charged to `work`, whether its
/// triangles are kept or not.
pub(super) fn tessellate(
    faces: &[ExactFace],
    styles: &[Option<usize>],
    work: &mut usize,
) -> Result<Tess> {
    let mut tess = Tess {
        points: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        faces: Vec::new(),
    };
    for (index, face) in faces.iter().enumerate() {
        let domain = face.domain.unwrap_or_else(|| face.surface.domain());
        if !domain.iter().all(|d| d.is_finite()) {
            continue;
        }
        let (nu, nv) = face.surface.steps(domain);
        let [u0, v0, u1, v1] = domain;
        let first = tess.points.len();
        if first + (nu + 1) * (nv + 1) > limits::CORNERS {
            return Err(Error::TooLarge);
        }
        *work = work
            .checked_sub((nu + 1) * (nv + 1) * face.surface.cost())
            .ok_or(Error::TooLarge)?;
        let mut points = Vec::with_capacity((nu + 1) * (nv + 1));
        for i in 0..=nu {
            let u = u0 + (u1 - u0) * i as f64 / nu as f64;
            for j in 0..=nv {
                let v = v0 + (v1 - v0) * j as f64 / nv as f64;
                points.push(scaled(face.surface.at(u, v), face.scale));
            }
        }
        let corner = |i: usize, j: usize| i * (nv + 1) + j;
        let mut triangles = Vec::with_capacity(2 * nu * nv);
        let mut normals = vec![[0.0f64; 3]; points.len()];
        for i in 0..nu {
            for j in 0..nv {
                let (a, b, c, d) = (
                    corner(i, j),
                    corner(i + 1, j),
                    corner(i + 1, j + 1),
                    corner(i, j + 1),
                );
                for t in [[a, b, c], [a, c, d]] {
                    let t = if face.forward { t } else { [t[0], t[2], t[1]] };
                    let [p, q, r] = t.map(|k| points.get(k).copied().unwrap_or([0.0; 3]));
                    let n = cross(sub(q, p), sub(r, p));
                    // A triangle with no area against its own size, at a
                    // pole or a point of a cone, is left out.
                    let (e, f) = (sub(q, p), sub(r, p));
                    let size = dot(e, e).max(dot(f, f));
                    let area = dot(n, n).sqrt();
                    if area.is_nan() || area <= 1e-9 * size {
                        continue;
                    }
                    for &k in &t {
                        if let Some(normal) = normals.get_mut(k) {
                            *normal = add(*normal, n);
                        }
                    }
                    triangles.push(t);
                }
            }
        }
        if triangles.is_empty() {
            continue;
        }
        tess.points
            .extend(points.iter().map(|p| p.map(|c| c as f32)));
        tess.normals
            .extend(normals.iter().map(|n| unit(*n).map(|c| c as f32)));
        let first32 = u32::try_from(first).map_err(|_| Error::TooLarge)?;
        tess.faces.push(Face {
            style: styles.get(index).copied().flatten(),
            first,
            triangles: triangles
                .into_iter()
                .map(|t| {
                    t.map(|k| {
                        // `k` is less than the corners of the face, which
                        // fit the limit checked above.
                        first32 + k as u32
                    })
                })
                .collect(),
            colors: Vec::new(),
        });
    }
    Ok(tess)
}

/// How many faces each body of a context has, to find where the styles
/// of a body begin.
pub(super) fn faces_before(bodies: &[Body], body: usize) -> usize {
    bodies
        .iter()
        .take(body)
        .map(|b| b.as_ref().map_or(0, Vec::len))
        .sum()
}

/// The span of `knots` that holds `t`, for a spline of `degree` over
/// `count` control points.
fn span(degree: usize, knots: &[f64], count: usize, t: f64) -> usize {
    let mut k = degree;
    while k + 1 < count && knots.get(k + 1).is_some_and(|&x| x <= t) {
        k += 1;
    }
    k
}

/// The point at `t` of a spline from the control points that bear on
/// span `k`, by the algorithm of de Boor.
fn blend(p: usize, knots: &[f64], k: usize, mut d: Vec<[f64; 4]>, t: f64) -> [f64; 4] {
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = (k + j).wrapping_sub(p);
            let lo = knots.get(i).copied().unwrap_or(0.0);
            let hi = knots.get(i.wrapping_add(p + 1 - r)).copied().unwrap_or(0.0);
            let a = if hi > lo { (t - lo) / (hi - lo) } else { 0.0 };
            let prev = d.get(j - 1).copied().unwrap_or([0.0; 4]);
            if let Some(cur) = d.get_mut(j) {
                for (c, q) in cur.iter_mut().zip(prev) {
                    *c = (1.0 - a) * q + a * *c;
                }
            }
        }
    }
    d.get(p).copied().unwrap_or([0.0; 4])
}

fn add(mut a: Point, b: Point) -> Point {
    for (x, y) in a.iter_mut().zip(b) {
        *x += y;
    }
    a
}

fn sub(a: Point, b: Point) -> Point {
    add(a, scaled(b, -1.0))
}

/// The point a share `f` of the way from `a` to `b`.
fn lerp(a: Point, b: Point, f: f64) -> Point {
    add(scaled(a, 1.0 - f), scaled(b, f))
}

fn scaled(a: Point, s: f64) -> Point {
    a.map(|c| c * s)
}

fn dot(a: Point, b: Point) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn cross(a: Point, b: Point) -> Point {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: Point) -> Point {
    let length = dot(a, a).sqrt();
    if length > 0.0 {
        scaled(a, 1.0 / length)
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use super::super::doubles;
    use super::*;

    /// Bits written as PRC writes them.
    #[derive(Default)]
    struct W {
        bits: Vec<bool>,
    }

    impl W {
        fn bit(&mut self, b: bool) -> &mut Self {
            self.bits.push(b);
            self
        }

        fn fixed(&mut self, n: u32, v: u32) -> &mut Self {
            for k in (0..n).rev() {
                self.bit(v >> k & 1 == 1);
            }
            self
        }

        fn signed(&mut self, n: u32, v: i64) -> &mut Self {
            self.bit(v < 0).fixed(n - 1, v.unsigned_abs() as u32)
        }

        fn char(&mut self, c: u8) -> &mut Self {
            self.fixed(8, u32::from(c))
        }

        fn uint(&mut self, mut v: u32) -> &mut Self {
            while v != 0 {
                self.bit(true).char(v as u8);
                v >>= 8;
            }
            self.bit(false)
        }

        /// -1, the index of no loop.
        fn minus_one(&mut self) -> &mut Self {
            self.bit(true).char(0xff).bit(false)
        }

        /// Any double: by the code of its exponent, its sign, then the
        /// rest of its bytes each written anew; 0 by its own code.
        fn double(&mut self, v: f64) -> &mut Self {
            if v == 0.0 {
                return self.bit(false).bit(true);
            }
            let bits = v.abs().to_bits();
            let template = bits & !((1u64 << 52) - 1);
            let &(_, length, code, _) = doubles::CODES
                .iter()
                .find(|c| !c.0 && c.3 == template)
                .unwrap();
            self.fixed(u32::from(length), code).bit(v < 0.0).bit(true);
            let bytes = bits.to_le_bytes();
            self.fixed(4, u32::from(bytes[6] & 0x0f));
            for k in (0..6).rev() {
                self.bit(true).char(bytes[k]);
            }
            self
        }

        fn doubles(&mut self, values: &[f64]) -> &mut Self {
            for &v in values {
                self.double(v);
            }
            self
        }

        fn bytes(&self) -> Vec<u8> {
            self.bits
                .chunks(8)
                .map(|c| {
                    c.iter()
                        .enumerate()
                        .fold(0u8, |b, (i, bit)| b | (u8::from(*bit) << (7 - i)))
                })
                .collect()
        }
    }

    /// A geometry section of one context with one body of B-rep data of
    /// one shell of the faces that `faces` writes, `n` of them.
    fn brep(n: u32, faces: impl Fn(&mut W)) -> Vec<u8> {
        scaled_brep(None, n, faces)
    }

    /// The same, in a context of a scale, when it has one.
    fn scaled_brep(scale: Option<f64>, n: u32, faces: impl Fn(&mut W)) -> Vec<u8> {
        let mut w = W::default();
        w.uint(GEOMETRY).uint(0).bit(true).uint(1);
        w.uint(TOPO_CONTEXT).uint(0).bit(true);
        w.char(0).double(1.0).double(0.0).bit(false);
        match scale {
            Some(scale) => w.bit(true).double(scale),
            None => w.bit(false),
        };
        w.uint(1);
        w.uint(TOPO_BREP_DATA).bit(false).char(0).uint(1);
        w.bit(false).uint(TOPO_CONNEX).bit(false).uint(1);
        w.bit(false).uint(TOPO_SHELL).bit(false).bit(false).uint(n);
        faces(&mut w);
        w.bytes()
    }

    /// A face on a surface of `kind`, whose content `surface` writes.
    fn face(w: &mut W, kind: u32, surface: impl Fn(&mut W)) {
        w.bit(false).uint(TOPO_FACE).bit(false);
        w.bit(false).uint(kind).bit(false).uint(0);
        surface(w);
        w.bit(false).bit(false).uint(0).minus_one().char(1);
    }

    /// A transformation that moves to `origin`, and the parameters of a
    /// domain with no change.
    fn placed(w: &mut W, origin: Point, domain: [f64; 4]) {
        w.bit(true).char(TRANSLATE).doubles(&origin);
        w.bit(false).doubles(&domain).doubles(&[1.0, 1.0, 0.0, 0.0]);
    }

    fn points(section: &[u8]) -> Vec<Point> {
        let contexts = Reader::new(section).geometry().unwrap();
        let faces = contexts[0][0].as_ref().unwrap();
        let tess = tessellate(faces, &[], &mut { WORK }).unwrap();
        assert!(!tess.faces.is_empty());
        tess.points.iter().map(|p| p.map(f64::from)).collect()
    }

    fn length(p: Point) -> f64 {
        dot(p, p).sqrt()
    }

    #[test]
    fn b096_a_sphere_a_cylinder_a_cone_and_a_torus_lie_where_they_say() {
        let half = PI / 2.0;
        let sphere = brep(1, |w| {
            face(w, SURF_SPHERE, |w| {
                placed(w, [10.0, 0.0, 0.0], [0.0, -half, 2.0 * PI, half]);
                w.double(2.0);
            });
        });
        let on_sphere = points(&sphere);
        for p in &on_sphere {
            assert!(
                (length(sub(*p, [10.0, 0.0, 0.0])) - 2.0).abs() < 1e-4,
                "{p:?}"
            );
        }
        let top = on_sphere.iter().map(|p| p[2]).fold(f64::MIN, f64::max);
        assert!((top - 2.0).abs() < 1e-4);

        let cylinder = brep(1, |w| {
            face(w, SURF_CYLINDER, |w| {
                placed(w, [0.0; 3], [0.0, 0.0, 2.0 * PI, 3.0]);
                w.double(0.5);
            });
        });
        for p in points(&cylinder) {
            assert!((length([p[0], p[1], 0.0]) - 0.5).abs() < 1e-5, "{p:?}");
            assert!((0.0..=3.0 + 1e-6).contains(&p[2]));
        }

        // A cone of radius 1 and height 2, as Asymptote writes it: its
        // radius shrinks to its point.
        let cone = brep(1, |w| {
            face(w, SURF_CONE, |w| {
                placed(w, [0.0; 3], [0.0, 0.0, 2.0 * PI, 2.0]);
                w.double(1.0).double(-(0.5f64).atan());
            });
        });
        for p in points(&cone) {
            let r = length([p[0], p[1], 0.0]);
            assert!((r - (1.0 - p[2] / 2.0)).abs() < 1e-5, "{p:?}");
        }

        let torus = brep(1, |w| {
            face(w, SURF_TORUS, |w| {
                placed(w, [0.0; 3], [0.0, 0.0, 2.0 * PI, 2.0 * PI]);
                w.double(3.0).double(0.5);
            });
        });
        for p in points(&torus) {
            let r = length([p[0], p[1], 0.0]);
            assert!((length([r - 3.0, p[2], 0.0]) - 0.5).abs() < 1e-5, "{p:?}");
        }
    }

    #[test]
    fn b096_a_ruled_surface_between_two_circles_is_a_disk() {
        // As Asymptote writes a disk: from a circle of radius 1 to one of
        // none, its angle run backwards.
        let disk = brep(1, |w| {
            face(w, SURF_RULED, |w| {
                w.bit(false).bit(false).doubles(&[0.0, 0.0, 1.0, 2.0 * PI]);
                w.doubles(&[1.0, -1.0, 0.0, 2.0 * PI]);
                for radius in [1.0, 0.0] {
                    w.bit(false).uint(CRV_CIRCLE).bit(false).uint(0).bit(true);
                    w.bit(false).doubles(&[0.0, 0.0, 1.0, 0.0]).double(radius);
                }
            });
        });
        let contexts = Reader::new(&disk).geometry().unwrap();
        let tess = tessellate(contexts[0][0].as_ref().unwrap(), &[], &mut { WORK }).unwrap();
        let mut area = 0.0;
        for t in &tess.faces[0].triangles {
            let [a, b, c] = t.map(|k| tess.points[k as usize].map(f64::from));
            assert!(a[2].abs() < 1e-9 && length(a) <= 1.0 + 1e-6);
            area += length(cross(sub(b, a), sub(c, a))) / 2.0;
        }
        assert!((area - PI).abs() < 0.05 * PI, "{area}");
    }

    #[test]
    fn b096_a_rational_nurbs_surface_is_round() {
        // A quarter of a cylinder of radius 1 and height 1: a rational
        // curve of degree 2 across, a line of degree 1 along; points are
        // written by their weights.
        let w2 = std::f64::consts::FRAC_1_SQRT_2;
        let surface = brep(1, |w| {
            face(w, SURF_NURBS, |w| {
                w.bit(true).uint(2).uint(1).uint(2).uint(1).uint(5).uint(3);
                for (x, y, weight) in [(1.0, 0.0, 1.0), (1.0, 1.0, w2), (0.0, 1.0, 1.0)] {
                    for z in [0.0, 1.0] {
                        w.doubles(&[x * weight, y * weight, z * weight, weight]);
                    }
                }
                w.doubles(&[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
                w.doubles(&[1.0, 3.0, 4.0, 4.0]);
                w.uint(0).uint(0);
            });
        });
        let round = points(&surface);
        assert!(round.len() > 9);
        for p in round {
            assert!((length([p[0], p[1], 0.0]) - 1.0).abs() < 1e-6, "{p:?}");
            assert!((0.0..=1.0 + 1e-9).contains(&p[2]));
        }
    }

    #[test]
    fn b096_compressed_patches_add_up_their_differences() {
        // Four planar quads of degree 1, as Asymptote writes compressed
        // faces: from the first corner, the next on each side, then the
        // far corner in each of the four ways.
        let tolerance = 0.25; // that of the points, a fifth of the body's
        let mut w = W::default();
        w.uint(GEOMETRY).uint(0).bit(true).uint(1);
        w.uint(TOPO_CONTEXT).uint(0).bit(true);
        w.char(0)
            .double(1.0)
            .double(0.0)
            .bit(false)
            .bit(false)
            .uint(1);
        w.uint(TOPO_BREP_DATA_COMPRESSED).bit(false).char(0);
        w.double(5.0 * tolerance);
        w.fixed(5, 1).fixed(1, 1).fixed(1, 0).fixed(1, 0).bit(true);
        w.bit(false).fixed(5, 3).fixed(3, 4);
        for way in 0..4u32 {
            w.bit(false).fixed(4, COMPRESSED_NURBS).bit(true).bit(false);
            w.fixed(5, 1).fixed(5, 1);
            for _ in 0..2 {
                w.fixed(16, 2).bit(false).fixed(2, 2).bit(true);
            }
            w.bit(false).bit(false).fixed(20, 7).fixed(20, 7);
            w.doubles(&[f64::from(way) * 10.0, 0.0, 0.0]);
            // Along v by 4 in y, along u by 4 in x, in steps.
            w.signed(8, 0).signed(8, 16).signed(8, 0);
            w.signed(8, 16).signed(8, 0).signed(8, 0);
            w.fixed(2, way);
            match way {
                1 => {
                    w.signed(8, 8);
                }
                2 => {
                    w.signed(8, 4).signed(8, -4);
                }
                3 => {
                    w.signed(8, 1).signed(8, 2).signed(8, 3);
                }
                _ => {}
            }
            w.bit(true).bit(true).bit(false);
        }
        for _ in 0..4 {
            w.bit(false);
        }
        for _ in 0..4 {
            w.bit(false);
        }
        let contexts = Reader::new(&w.bytes()).geometry().unwrap();
        let faces = contexts[0][0].as_ref().unwrap();
        assert_eq!(faces.len(), 4);
        let far: Vec<Point> = faces.iter().map(|f| f.surface.at(1.0, 1.0)).collect();
        let near = |p: Point, q: Point| length(sub(p, q)) < 1e-9;
        // The plain sum of the sides; then up the normal by 2; then 1
        // along the first side and 1 back across it, in the plane; then
        // by its own difference.
        assert!(near(far[0], [4.0, 4.0, 0.0]), "{:?}", far[0]);
        assert!(near(far[1], [14.0, 4.0, 2.0]), "{:?}", far[1]);
        assert!(near(far[2], [25.0, 3.0, 0.0]), "{:?}", far[2]);
        assert!(near(far[3], [34.25, 4.5, 0.75]), "{:?}", far[3]);
        assert!(near(faces[0].surface.at(0.5, 0.5), [2.0, 2.0, 0.0]));
    }

    #[test]
    fn b096_a_face_trimmed_by_loops_leaves_its_body_out() {
        let mut section = W::default();
        section.uint(GEOMETRY).uint(0).bit(true).uint(1);
        section.uint(TOPO_CONTEXT).uint(0).bit(true);
        section
            .char(0)
            .double(1.0)
            .double(0.0)
            .bit(false)
            .bit(false)
            .uint(2);
        section.uint(TOPO_BREP_DATA).bit(false).char(0).uint(1);
        section.bit(false).uint(TOPO_CONNEX).bit(false).uint(1);
        section
            .bit(false)
            .uint(TOPO_SHELL)
            .bit(false)
            .bit(false)
            .uint(1);
        section.bit(false).uint(TOPO_FACE).bit(false);
        section.bit(false).uint(SURF_CYLINDER).bit(false).uint(0);
        placed(&mut section, [0.0; 3], [0.0, 0.0, 1.0, 1.0]);
        section.double(1.0);
        section.bit(false).bit(false).uint(1);
        let contexts = Reader::new(&section.bytes()).geometry().unwrap();
        assert_eq!(contexts.len(), 1);
        assert!(contexts[0].iter().all(Option::is_none));
    }

    #[test]
    fn b096_the_extra_geometry_gives_each_face_its_style() {
        let mut w = W::default();
        w.uint(EXTRA_GEOMETRY).uint(0).bit(true).uint(1);
        w.uint(2)
            .uint(TOPO_BREP_DATA)
            .uint(TOPO_BREP_DATA_COMPRESSED)
            .double(1.0);
        w.uint(1).uint(TOPO_FACE).uint(3);
        w.bit(true).bit(false).uint(1).uint(3).char(1).char(0);
        w.bit(false);
        w.bit(true).bit(true);
        let styles = Reader::new(&w.bytes()).face_styles(&[3]).unwrap();
        assert_eq!(styles, vec![vec![Some(2), None, Some(2)]]);
    }

    #[test]
    fn b096_a_face_with_its_parameters_swapped_is_laid_out_along_its_angle() {
        // A cylinder whose face runs along its height in u and around it
        // in v: the steps go around in v.
        let cylinder = brep(1, |w| {
            face(w, SURF_CYLINDER, |w| {
                w.bit(true).char(TRANSLATE).doubles(&[0.0; 3]);
                w.bit(true)
                    .doubles(&[0.0, 0.0, 3.0, 2.0 * PI])
                    .doubles(&[1.0, 1.0, 0.0, 0.0]);
                w.double(0.5);
            });
        });
        let points = points(&cylinder);
        assert_eq!(points.len(), 2 * 33);
        for p in &points {
            assert!((length([p[0], p[1], 0.0]) - 0.5).abs() < 1e-5, "{p:?}");
        }
    }

    #[test]
    fn b096_a_context_of_a_scale_scales_its_bodies() {
        let sphere = scaled_brep(Some(3.0), 1, |w| {
            face(w, SURF_SPHERE, |w| {
                placed(w, [1.0, 0.0, 0.0], [0.0, -PI / 2.0, 2.0 * PI, PI / 2.0]);
                w.double(2.0);
            });
        });
        for p in points(&sphere) {
            assert!(
                (length(sub(p, [3.0, 0.0, 0.0])) - 6.0).abs() < 1e-4,
                "{p:?}"
            );
        }
    }

    #[test]
    fn b096_a_small_face_far_from_the_origin_is_kept() {
        let cylinder = brep(1, |w| {
            face(w, SURF_CYLINDER, |w| {
                placed(w, [1e5, 0.0, 0.0], [0.0, 0.0, 2.0 * PI, 1e-3]);
                w.double(1e-3);
            });
        });
        assert_eq!(points(&cylinder).len(), 33 * 2);
    }

    #[test]
    fn b096_a_geometry_larger_than_its_budget_leaves_the_rest_out() {
        let sphere = brep(1, |w| {
            face(w, SURF_SPHERE, |w| {
                placed(w, [0.0; 3], [0.0, 0.0, 1.0, 1.0]);
                w.double(1.0);
            });
        });
        let mut reader = Reader::new(&sphere);
        reader.budget = 4;
        let contexts = reader.geometry().unwrap();
        assert!(matches!(contexts.as_slice(), [c] if matches!(c.as_slice(), [None])));
        // The work of laying it out is bounded too, faces left out or not.
        let contexts = Reader::new(&sphere).geometry().unwrap();
        let faces = contexts[0][0].as_ref().unwrap();
        assert!(matches!(
            tessellate(faces, &[], &mut 10),
            Err(Error::TooLarge)
        ));
    }

    #[test]
    fn b096_each_context_of_the_extra_geometry_starts_with_no_style() {
        let mut w = W::default();
        w.uint(EXTRA_GEOMETRY).uint(0).bit(true).uint(2);
        // A context of one face and two styles, the second not kept.
        w.uint(0).uint(1).uint(TOPO_FACE).uint(2);
        w.bit(true).bit(false).uint(1).uint(3).char(1).char(0);
        w.bit(true).bit(true);
        // A context whose face is written as the current graphics.
        w.uint(0).uint(1).uint(TOPO_FACE).uint(1);
        w.bit(true).bit(true);
        let styles = Reader::new(&w.bytes()).face_styles(&[1, 1]).unwrap();
        assert_eq!(styles, vec![vec![Some(2)], vec![None]]);
    }
}

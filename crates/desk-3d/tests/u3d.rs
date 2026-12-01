// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The U3D reader, through `import`, against the files of
//! `tests/data/u3d` (see its `make_u3d.py`): one written by ECMA-363 in
//! plain values, and meshes that MeshLab exports as progressions of
//! compressed values, each compared with the OBJ it was made from (D-033).

use desk_3d::{Error, Format, Import, Mesh, Scene, import, read};

fn data(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/data/u3d/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn scene(name: &str) -> Scene {
    let bytes = data(name);
    assert_eq!(Format::sniff(&bytes), None, "{name}");
    assert_eq!(Import::sniff(&bytes), Some(Import::U3d), "{name}");
    read(&import(&bytes, &mut |_| panic!("a U3D names no file")).unwrap()).unwrap()
}

/// The scene of an OBJ beside the U3D files.
fn obj(name: &str) -> Scene {
    let bytes = data(name);
    read(
        &import(&bytes, &mut |file| {
            std::fs::read(format!(
                "{}/tests/data/u3d/{file}",
                env!("CARGO_MANIFEST_DIR")
            ))
            .ok()
        })
        .unwrap(),
    )
    .unwrap()
}

/// A corner of a triangle, with its color.
type Corner = ([f32; 3], Option<[f32; 3]>);

/// The corners of the triangles of a scene.
fn triangles(scene: &Scene) -> Vec<[Corner; 3]> {
    let corner = |m: &Mesh, i: u32| {
        let i = i as usize;
        (m.positions[i], m.colors.get(i).copied())
    };
    scene
        .meshes
        .iter()
        .flat_map(|m| m.triangles.iter().map(move |t| t.map(|i| corner(m, i))))
        .collect()
}

fn near(a: [f32; 3], b: [f32; 3], by: f32) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= by)
}

/// That the triangles of a U3D are those of its OBJ, corner by corner in
/// the same turn, and of the same colors. MeshLab writes a mesh Z up as
/// (-x, z, y), which the reader turns Y up as (-x, y, -z).
fn same_as_obj(u3d: &Scene, obj: &Scene, colors: bool) {
    let theirs = triangles(obj);
    let ours = triangles(u3d);
    assert_eq!(ours.len(), theirs.len());
    for t in &ours {
        let back = t.map(|(p, c)| ([-p[0], p[1], -p[2]], c));
        let found = theirs.iter().any(|o| {
            (0..3).any(|turn| {
                (0..3).all(|k| {
                    let (p, c) = back[k];
                    let (q, d) = o[(k + turn) % 3];
                    near(p, q, 1e-3) && (!colors || near(c.unwrap(), d.unwrap(), 1e-3))
                })
            })
        });
        assert!(found, "{t:?}");
    }
}

#[test]
fn w116_a_u3d_of_plain_values_places_its_mesh_in_each_of_its_parents() {
    let scene = scene("model.u3d");
    // A quad of two shadings, in two places.
    assert_eq!(scene.triangle_count(), 4);
    assert_eq!(scene.meshes.len(), 4);
    let mut red = Vec::new();
    let mut blue = Vec::new();
    for m in &scene.meshes {
        assert_eq!(m.triangles.len(), 1);
        match m.material.color {
            [1.0, 0.0, 0.0, 1.0] => {
                assert!(!m.material.translucent);
                red.push(m);
            }
            [0.0, 0.0, 1.0, 0.5] => {
                assert!(m.material.translucent);
                blue.push(m);
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!((red.len(), blue.len()), (2, 2));
    // The quad is in the plane Z = 0 of the file, which is Z up: Y = 0,
    // from Z = 0 back to Z = -1. Its group moves it 10 along X; its
    // other parent, 5 up.
    let mut places: Vec<[f32; 3]> = red
        .iter()
        .map(|m| {
            let mut lo = [f32::INFINITY; 3];
            for p in &m.positions {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k]);
                }
            }
            lo
        })
        .collect();
    places.sort_by(|a, b| a[0].total_cmp(&b[0]));
    assert_eq!(places, vec![[0.0, 5.0, -1.0], [10.0, 0.0, -1.0]]);
    // The red triangle is the one with the corner at X = 1, Y = 0 of
    // the file.
    for m in &red {
        assert!(
            m.positions
                .iter()
                .any(|p| p[2] == 0.0 && (p[0] == 1.0 || p[0] == 11.0))
        );
    }
}

#[test]
fn w116_a_progressive_u3d_of_meshlab_is_the_mesh_it_was_made_from() {
    let scene = scene("sphere.u3d");
    assert_eq!(scene.triangle_count(), 320);
    same_as_obj(&scene, &obj("sphere.obj"), false);
    // The normals are made from the faces, smooth over the sphere.
    let mesh = &scene.meshes[0];
    assert_eq!(mesh.normals.len(), mesh.positions.len());
    for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
        let length = p.iter().map(|c| c * c).sum::<f32>().sqrt();
        let dot: f32 = p.iter().zip(n).map(|(a, b)| a * b).sum::<f32>() / length;
        assert!(dot > 0.9, "{p:?} {n:?}");
    }
}

#[test]
fn w116_the_colors_of_the_corners_of_a_u3d_are_read() {
    let scene = scene("colored.u3d");
    assert_eq!(scene.triangle_count(), 80);
    same_as_obj(&scene, &obj("colored.obj"), true);
}

#[test]
fn w116_a_u3d_keeps_the_texture_of_its_shader() {
    let scene = scene("quad.u3d");
    assert_eq!(scene.triangle_count(), 2);
    assert_eq!(scene.textures.len(), 1);
    let texture = &scene.textures[0];
    assert_eq!((texture.width, texture.height), (8, 8));
    // Red on the left, blue on the right, as near as MeshLab's JPEG
    // keeps them.
    let pixel = |x: usize| &texture.rgba[x * 4..x * 4 + 3];
    assert!(
        pixel(0)[0] > 240 && pixel(0)[1] < 16 && pixel(0)[2] < 16,
        "{:?}",
        pixel(0)
    );
    assert!(
        pixel(7)[0] < 16 && pixel(7)[1] < 16 && pixel(7)[2] > 240,
        "{:?}",
        pixel(7)
    );
    let mesh = &scene.meshes[0];
    assert_eq!(mesh.material.texture, Some(0));
    // Each corner has the coordinates it has in the OBJ, the same in a
    // texture that repeats.
    assert_eq!(mesh.uvs.len(), mesh.positions.len());
    for (p, uv) in mesh.positions.iter().zip(&mesh.uvs) {
        let expected = [-p[0], p[1]];
        let fract = |v: f32| v - v.floor();
        assert!(
            (fract(uv[0] + 1e-4) - fract(expected[0] + 1e-4)).abs() < 1e-3,
            "{p:?} {uv:?}"
        );
        assert!(
            (fract(uv[1] + 1e-4) - fract(expected[1] + 1e-4)).abs() < 1e-3,
            "{p:?} {uv:?}"
        );
    }
}

#[test]
fn w116_u3d_is_among_the_formats_that_are_imported() {
    assert!(Import::ALL.contains(&Import::U3d));
    assert_eq!(Import::U3d.extension(), "u3d");
    assert_eq!(Import::U3d.media_type(), "model/u3d");
}

#[test]
fn w116_a_broken_u3d_gives_an_error() {
    let bytes = data("sphere.u3d");
    // Cut short, the last block goes past the end.
    assert!(matches!(
        import(&bytes[..bytes.len() - 100], &mut |_| None),
        Err(Error::Malformed(_))
    ));
    // A header alone has no mesh.
    assert_eq!(import(&bytes[..36], &mut |_| None), Err(Error::Empty));
    // Any byte changed gives a scene or an error, never a panic.
    for i in (36..bytes.len()).step_by(3) {
        let mut broken = bytes.clone();
        broken[i] ^= 0x5A;
        let _ = import(&broken, &mut |_| None);
    }
}

#[test]
fn b_094_the_sets_of_lines_and_points_of_a_u3d_are_read_with_their_colors() {
    let scene = scene("sets.u3d");
    assert_eq!(scene.triangle_count(), 0);
    let lines: Vec<_> = scene
        .meshes
        .iter()
        .filter(|m| !m.lines.is_empty())
        .collect();
    let points: Vec<_> = scene
        .meshes
        .iter()
        .filter(|m| !m.points.is_empty())
        .collect();
    assert_eq!((lines.len(), points.len()), (1, 1));
    // The outline of the square, Z up turned Y up: each line by its ends
    // and its color, which a step gives as it differs from the color of
    // the lines at the position it splits from.
    let mesh = lines[0];
    let red = [1.0, 0.0, 0.0];
    let green = [0.0, 1.0, 0.0];
    let blue = [0.0, 0.0, 1.0];
    let found: Vec<_> = mesh
        .lines
        .iter()
        .map(|l| {
            let [a, b] = l.map(|i| mesh.positions[i as usize]);
            (a, b, mesh.colors[l[0] as usize], mesh.colors[l[1] as usize])
        })
        .collect();
    let expected = [
        ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], red),
        ([1.0, 0.0, 0.0], [1.0, 0.0, -1.0], green),
        ([1.0, 0.0, -1.0], [0.0, 0.0, -1.0], blue),
        ([0.0, 0.0, 0.0], [0.0, 0.0, -1.0], blue),
    ];
    assert_eq!(found.len(), expected.len());
    for ((a, b, ca, cb), (ea, eb, color)) in found.iter().zip(expected) {
        assert!(near(*a, ea, 1e-6) && near(*b, eb, 1e-6), "{a:?} {b:?}");
        assert!(
            near(*ca, color, 1e-6) && near(*cb, color, 1e-6),
            "{ca:?} {cb:?}"
        );
    }
    // The points, 2 apart, blue by their shader, in their node moved 5
    // along X.
    let mesh = points[0];
    let at: Vec<_> = mesh
        .points
        .iter()
        .map(|&p| mesh.positions[p as usize])
        .collect();
    assert_eq!(at, [[5.0, 0.0, 0.0], [7.0, 0.0, 0.0]]);
    assert!(mesh.colors.is_empty());
    assert_eq!(mesh.material.color, [0.0, 0.0, 1.0, 1.0]);
    // Drawn from above, the lines show in their colors.
    let above = desk_3d::View {
        pitch: 90.0,
        ..desk_3d::View::default()
    };
    let image = desk_3d::render(&scene, above, 64, 64).unwrap();
    assert!(image.chunks(4).any(|p| p[0] > 200 && p[1] < 50));
    assert!(image.chunks(4).any(|p| p[1] > 200 && p[0] < 50));
}

/// The width and the height of what is drawn of a scene seen from
/// above, at a time.
fn extent(scene: &Scene, seconds: f32) -> (usize, usize) {
    let above = desk_3d::View {
        pitch: 90.0,
        ..desk_3d::View::default()
    };
    let image = desk_3d::render_at(scene, above, seconds, 64, 64).unwrap();
    let drawn: Vec<(usize, usize)> = image
        .chunks(4)
        .enumerate()
        .filter(|(_, p)| p[3] > 128)
        .map(|(i, _)| (i % 64, i / 64))
        .collect();
    let span = |v: Vec<usize>| v.iter().max().unwrap() - v.iter().min().unwrap() + 1;
    (
        span(drawn.iter().map(|p| p.0).collect()),
        span(drawn.iter().map(|p| p.1).collect()),
    )
}

#[test]
fn b_094_a_node_of_a_u3d_turns_as_its_motion_says() {
    let scene = scene("animated.u3d");
    // Its three keys at twice their speed: 1 s.
    let animation = scene.animation.as_ref().expect("an animation");
    assert!((animation.duration() - 1.0).abs() < 1e-4);
    // Seen from above, the bar lies along X at the start, along Z after a
    // quarter turn, and along X again after a half turn.
    let (w, h) = extent(&scene, 0.0);
    assert!(w > 3 * h, "{w} {h}");
    let (w, h) = extent(&scene, 0.5);
    assert!(h > 3 * w, "{w} {h}");
    let (w, h) = extent(&scene, 1.0);
    assert!(w > 3 * h, "{w} {h}");
}

#[test]
fn b_094_a_u3d_brings_the_files_it_names_beside_it() {
    // A file that names sets.u3d, its world hung from a group moved 10
    // along X, and a texture in quad.png.
    let bytes = data("beside.u3d");
    let mut asked = Vec::new();
    let glb = import(&bytes, &mut |file| {
        asked.push(file.to_owned());
        std::fs::read(format!(
            "{}/tests/data/u3d/{file}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .ok()
    })
    .unwrap();
    assert_eq!(asked, ["sets.u3d", "quad.png"]);
    let scene = read(&glb).unwrap();
    let lines = scene.meshes.iter().find(|m| !m.lines.is_empty()).unwrap();
    let start = lines.positions[lines.lines[0][0] as usize];
    assert_eq!(start, [10.0, 0.0, 0.0]);
    let points = scene.meshes.iter().find(|m| !m.points.is_empty()).unwrap();
    assert_eq!(
        points.positions[points.points[0] as usize],
        [15.0, 0.0, 0.0]
    );
    // The quad keeps the picture beside it.
    let quad = scene
        .meshes
        .iter()
        .find(|m| !m.triangles.is_empty())
        .unwrap();
    let texture = &scene.textures[quad.material.texture.unwrap()];
    assert_eq!((texture.width, texture.height), (8, 8));
    assert_eq!(&texture.rgba[..4], &[255, 0, 0, 255]);
    // Without the files beside it, the quad is drawn with no texture.
    let scene = read(&import(&bytes, &mut |_| None).unwrap()).unwrap();
    assert!(scene.meshes.iter().all(|m| m.lines.is_empty()));
    assert!(scene.textures.is_empty());
}

#[test]
fn b_094_a_broken_file_beside_a_u3d_leaves_it_whole() {
    // sets.u3d is a U3D cut short: the file that names it reads alone,
    // its quad with the picture beside it.
    let bytes = data("beside.u3d");
    let glb = import(&bytes, &mut |file| {
        if file == "sets.u3d" {
            return Some(data("sets.u3d")[..40].to_vec());
        }
        std::fs::read(format!(
            "{}/tests/data/u3d/{file}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .ok()
    })
    .unwrap();
    let scene = read(&glb).unwrap();
    assert!(scene.meshes.iter().all(|m| m.lines.is_empty()));
    assert_eq!(scene.textures.len(), 1);
}

#[test]
fn b_094_the_files_a_named_u3d_names_are_found_from_its_folder() {
    // beside.u3d, with sets.u3d renamed s/ts.u3d, names itself in a
    // folder below: each copy finds the files it names from its own
    // folder, down to the depth the reader allows.
    let mut bytes = data("beside.u3d");
    let at = bytes.windows(8).position(|w| w == b"sets.u3d").unwrap();
    bytes[at..at + 8].copy_from_slice(b"s/ts.u3d");
    let mut asked = Vec::new();
    let copy = bytes.clone();
    import(&bytes, &mut |file| {
        asked.push(file.to_owned());
        if file.ends_with("ts.u3d") {
            Some(copy.clone())
        } else {
            std::fs::read(format!(
                "{}/tests/data/u3d/quad.png",
                env!("CARGO_MANIFEST_DIR")
            ))
            .ok()
        }
    })
    .unwrap();
    assert_eq!(
        asked,
        [
            "s/ts.u3d",
            "s/s/ts.u3d",
            "s/s/s/ts.u3d",
            "s/s/s/s/ts.u3d",
            "s/s/s/s/quad.png",
            "s/s/s/quad.png",
            "s/s/quad.png",
            "s/quad.png",
            "quad.png",
        ]
    );
}

#[test]
fn b_094_a_u3d_names_no_file_outside_its_folder() {
    // The name of the file it names, of the same length, leaves the
    // folder: nothing is asked for it.
    for name in [b"../a.u3d", b".hidden/", b"a\\..\\..\\"] {
        let mut bytes = data("beside.u3d");
        let at = bytes.windows(8).position(|w| w == b"sets.u3d").unwrap();
        bytes[at..at + 8].copy_from_slice(&name[..8]);
        let mut asked = Vec::new();
        import(&bytes, &mut |file| {
            asked.push(file.to_owned());
            None
        })
        .unwrap();
        assert_eq!(asked, ["quad.png"], "{}", String::from_utf8_lossy(name));
    }
}

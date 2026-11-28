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

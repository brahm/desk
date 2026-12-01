# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: MPL-2.0

"""Makes the U3D files of the tests of desk-3d. Run it from this folder:
python3 make_u3d.py

model.u3d and sets.u3d are written here by ECMA-363 itself, in the
profile whose values are not compressed: a quad of two shadings in two
places, with a base mesh and no progression, a set of lines and one of
points, a bar that a motion turns, and a file that names sets.u3d and
quad.png beside it. The others are made by the U3D export of
MeshLab, through PyMeshLab (pip install pymeshlab), each beside the OBJ
of the mesh it was made from, which the tests compare it with: those
files have no base mesh, as MeshLab writes them, and give their meshes as
a progression of compressed values. PyMeshLab writes U3D only with
U3D_LIBDIR naming the folder of its libIFX libraries and in a UTF-8
locale; when they cannot be found, only model.u3d is made."""

import os
import struct
import subprocess
import sys
import zlib


def block(kind, data):
    pad = b"\0" * (-len(data) % 4)
    return struct.pack("<III", kind, len(data), 0) + data + pad


def string(s):
    b = s.encode()
    return struct.pack("<H", len(b)) + b


def u32(*v):
    return struct.pack("<%dI" % len(v), *v)


def f32(*v):
    return struct.pack("<%df" % len(v), *v)


IDENTITY = (1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1)


def matrix(x=0.0, y=0.0, z=0.0):
    return f32(*IDENTITY[:12], x, y, z, 1)


def chain(name, kind, blocks):
    data = string(name) + u32(kind, 0)
    data += b"\0" * (-len(data) % 4)
    data += u32(len(blocks)) + b"".join(blocks)
    return block(0xFFFFFF14, data)


def model():
    """A quad of side 1 in the plane Z = 0, its two triangles in two
    shadings, red and a blue that lets half through, in two places: in a
    group moved 10 along X, and 5 up along Z."""
    group = chain("Group", 0, [block(0xFFFFFF21, string("Group") + u32(1) + string("") + matrix(x=10))])
    node = block(
        0xFFFFFF22,
        string("Quad") + u32(2) + string("Group") + matrix() + string("") + matrix(z=5)
        + string("QuadMesh") + u32(3),
    )
    shading = block(
        0xFFFFFF45,
        string("Quad") + u32(1, 1, 2) + u32(1) + string("Red") + u32(1) + string("Glass"),
    )
    lamp = chain("Lamp", 0, [block(0xFFFFFF23, string("Lamp") + u32(1) + string("") + matrix(z=9) + string("Light"))])
    shadings = u32(0, 0, 0) + u32(0, 0, 1)
    declaration = block(
        0xFFFFFF31,
        string("QuadMesh") + u32(0) + u32(1)  # no normals
        + u32(2, 4, 0, 0, 0, 0) + u32(2) + shadings
        + u32(4, 4) + u32(1000, 1000, 1000) + f32(1, 1, 1, 1, 1) + f32(0.9, 0.5, 0.985)
        + u32(0),  # no bones
    )
    resource = chain("QuadMesh", 1, [declaration])

    def shader(name, material):
        return block(
            0xFFFFFF53,
            string(name) + u32(1) + f32(0) + u32(0x617, 0x606, 1) + u32(0, 0) + string(material),
        )

    def material(name, rgb, opacity):
        return block(
            0xFFFFFF54,
            string(name) + u32(0x3F) + f32(0, 0, 0) + f32(*rgb) + f32(0, 0, 0) + f32(0, 0, 0)
            + f32(0) + f32(opacity),
        )

    base = block(
        0xFFFFFF3B,
        string("QuadMesh") + u32(0) + u32(2, 4, 0, 0, 0, 0)
        + f32(0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0)
        + u32(0, 0, 1, 2) + u32(1, 0, 2, 3),
    )
    declarations = (group + chain("Quad", 0, [node, shading]) + lamp + resource
                    + shader("Red", "RedMat") + shader("Glass", "GlassMat")
                    + material("RedMat", (1, 0, 0), 1) + material("GlassMat", (0, 0, 1), 0.5))
    rest = base
    header_size = 12 + 24
    size = header_size + len(declarations) + len(rest)
    # The profile of no compression, UTF-8.
    header = block(0x00443355, struct.pack("<hhIIQI", 0, 0, 0x4, header_size + len(declarations), size, 106))
    with open("model.u3d", "wb") as f:
        f.write(header + declarations + rest)


def sets():
    """A line set and a point set, written as the decoder of reference reads them,
    in the profile whose values are not compressed (B-094): the outline
    of a square of side 1 in the plane Z = 0, its bottom red, its right
    side green and its top and left blue, each color given as it differs
    from the one predicted; and two points 2 apart along X, blue by
    their shader."""
    def u8(*v):
        return struct.pack("<%dB" % len(v), *v)

    def node(name, resource, x=0.0):
        return block(0xFFFFFF22, string(name) + u32(1) + string("") + matrix(x=x)
                     + string(resource) + u32(3))

    def declaration(kind, name, items, positions, diffuse, attributes):
        return block(kind, string(name) + u32(0) + u32(0)
                     + u32(items, positions, 0, diffuse, 0, 0) + u32(1)
                     + u32(attributes, 0, 0)
                     + u32(1000, 1000, 1000) + f32(0.5, 1, 1, 0.25, 1)
                     + u32(0, 0, 0) + u32(0))

    def step(split, signs, mags, items):
        return u32(split) + u8(signs) + u32(*mags) + u32(0) + u32(len(items)) + b"".join(items)

    def new(signs, mags):
        # A normal index, then a color not the same as the last.
        return u32(0) + u8(0) + u8(signs) + u32(*mags)

    same = u32(0) + u8(1)
    # Colors are kept as blue, green, red and alpha; each step of them
    # is worth 0.25. Red, from nothing predicted.
    red = new(0, (0, 0, 4, 4))
    # Green, from the red of the line at the position split from.
    green = new(4, (0, 4, 4, 0))
    # Blue, from the green there.
    blue = new(2, (4, 4, 0, 0))
    lines = (string("FrameSet") + u32(0) + u32(0, 4)
             + step(0, 0, (0, 0, 0), [])
             + step(0, 0, (2, 0, 0), [u32(0, 0) + red + same])
             + step(1, 0, (0, 2, 0), [u32(0, 1) + green + same])
             + step(2, 1, (2, 0, 0), [u32(0, 2) + blue + same, u32(0, 0) + same + same]))
    points = (string("DotSet") + u32(0) + u32(0, 2)
              + step(0, 0, (0, 0, 0), [u32(0) + u32(0)])
              + step(0, 0, (4, 0, 0), [u32(0) + u32(0)]))
    shader = block(0xFFFFFF53, string("Blue") + u32(1) + f32(0) + u32(0x617, 0x606, 1)
                   + u32(0, 0) + string("BlueMat"))
    material = block(0xFFFFFF54, string("BlueMat") + u32(0x3F) + f32(0, 0, 0) + f32(0, 0, 1)
                     + f32(0, 0, 0) + f32(0, 0, 0) + f32(0) + f32(1))
    declarations = (chain("Frame", 0, [node("Frame", "FrameSet")])
                    + chain("Dots", 0, [node("Dots", "DotSet", x=5),
                                        block(0xFFFFFF45, string("Dots") + u32(1, 4, 1) + u32(1)
                                              + string("Blue"))])
                    + chain("FrameSet", 1, [declaration(0xFFFFFF37, "FrameSet", 4, 4, 8, 1)])
                    + chain("DotSet", 1, [declaration(0xFFFFFF36, "DotSet", 2, 2, 0, 0)])
                    + shader + material)
    rest = block(0xFFFFFF3F, lines) + block(0xFFFFFF3E, points)
    header_size = 12 + 24
    size = header_size + len(declarations) + len(rest)
    header = block(0x00443355, struct.pack("<hhIIQI", 0, 0, 0x4, header_size + len(declarations), size, 106))
    with open("sets.u3d", "wb") as f:
        f.write(header + declarations + rest)


def animated():
    """A bar along X, 1 long and 0.2 wide in the plane Z = 0, that its
    node turns about Z by a motion of three keys, at twice its speed
    (B-094): a quarter turn at 1 s, quantized as it differs from the
    first key, then a half turn at 2 s, moved 2 along X, as plain
    numbers."""
    def u8(*v):
        return struct.pack("<%dB" % len(v), *v)

    node = block(0xFFFFFF22, string("Bar") + u32(1) + string("") + matrix() + string("BarMesh") + u32(3))
    animation = block(0xFFFFFF43, string("Bar") + u32(1) + u32(0x5) + f32(1) + u32(1)
                      + string("Turn") + u32(0) + f32(0) + f32(2) + f32(0))
    declaration = block(
        0xFFFFFF31,
        string("BarMesh") + u32(0) + u32(1)
        + u32(2, 4, 0, 0, 0, 0) + u32(1) + u32(0, 0, 0)
        + u32(4, 4) + u32(1000, 1000, 1000) + f32(1, 1, 1, 1, 1) + f32(0.9, 0.5, 0.985)
        + u32(0),
    )
    base = block(
        0xFFFFFF3B,
        string("BarMesh") + u32(0) + u32(2, 4, 0, 0, 0, 0)
        + f32(0, 0, 0, 1, 0, 0, 1, 0.2, 0, 0, 0.2, 0)
        + u32(0, 0, 1, 2) + u32(0, 0, 2, 3),
    )
    # A quarter turn about Z as it differs from the key before: z is
    # sin 45 degrees in steps of 1/1024, w made of the rest.
    quarter = u8(0) + u32(0, 0, 724)
    motion = block(
        0xFFFFFF56,
        string("Turn") + u32(1) + f32(1 / 16, 1 / 1024)
        + string("Key") + u32(3) + f32(1, 1)
        # The first key: plain numbers, from no time, no displacement, no
        # turn and a scale of 1.
        + f32(0) + f32(0, 0, 0) + f32(1, 0, 0, 0) + f32(0, 0, 0)
        # The second: quantized, 16 steps of 1/16 s later.
        + u8(0) + u32(16) + u8(0) + u32(0, 0, 0) + quarter + u8(0) + u32(0, 0, 0)
        # The last: plain numbers, a half turn as it is, the others as
        # they differ.
        + f32(1) + f32(2, 0, 0) + f32(0, 0, 0, 1) + f32(0, 0, 0),
    )
    declarations = chain("Bar", 0, [node, animation]) + chain("BarMesh", 1, [declaration]) + motion
    rest = base
    header_size = 12 + 24
    size = header_size + len(declarations) + len(rest)
    header = block(0x00443355, struct.pack("<hhIIQI", 0, 0, 0x4, header_size + len(declarations), size, 106))
    with open("animated.u3d", "wb") as f:
        f.write(header + declarations + rest)


def beside():
    """A file that names files beside it (B-094): sets.u3d, its world
    hung from a group moved 10 along X, and the picture of the texture
    of a quad, quad.png, red on its left half and blue on its right."""
    def u8(*v):
        return struct.pack("<%dB" % len(v), *v)

    holder = chain("Holder", 0, [block(0xFFFFFF21, string("Holder") + u32(1) + string("") + matrix(x=10))])
    reference = block(0xFFFFFF12, string("Sets") + u32(0) + u32(1) + string("sets.u3d") + u32(0) + u8(0)
                      + string("Holder"))
    node = block(0xFFFFFF22, string("Pic") + u32(1) + string("") + matrix(z=-5) + string("PicMesh") + u32(3))
    shading = block(0xFFFFFF45, string("Pic") + u32(1, 1, 1) + u32(1) + string("PicShader"))
    declaration = block(
        0xFFFFFF31,
        string("PicMesh") + u32(0) + u32(1)
        + u32(2, 4, 0, 0, 0, 4) + u32(1) + u32(0, 1, 2, 0)
        + u32(4, 4) + u32(1000, 1000, 1000) + f32(1, 1, 1, 1, 1) + f32(0.9, 0.5, 0.985)
        + u32(0),
    )
    base = block(
        0xFFFFFF3B,
        string("PicMesh") + u32(0) + u32(2, 4, 0, 0, 0, 4)
        + f32(0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0)
        + f32(0, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1, 0, 0)
        + u32(0, 0, 0, 1, 1, 2, 2) + u32(0, 0, 0, 2, 2, 3, 3),
    )
    shader = block(0xFFFFFF53, string("PicShader") + u32(1) + f32(0) + u32(0x617, 0x606, 1) + u32(1, 0)
                   + string("WhiteMat") + string("Pic") + f32(1) + u8(0, 0) + f32(0) + u8(0)
                   + f32(*IDENTITY) + u8(0))
    material = block(0xFFFFFF54, string("WhiteMat") + u32(0x3F) + f32(0, 0, 0) + f32(1, 1, 1)
                     + f32(0, 0, 0) + f32(0, 0, 0) + f32(0) + f32(1))
    # A PNG with its colors in quad.png beside the file.
    texture = block(0xFFFFFF55, string("Pic") + u32(8, 8) + u8(0) + u32(1)
                    + u8(2, 0x0E) + struct.pack("<H", 1) + u32(1) + string("quad.png"))
    declarations = (holder + reference + chain("Pic", 0, [node, shading])
                    + chain("PicMesh", 1, [declaration]) + shader + material + texture)
    rest = base
    header_size = 12 + 24
    size = header_size + len(declarations) + len(rest)
    header = block(0x00443355, struct.pack("<hhIIQI", 0, 0, 0x4, header_size + len(declarations), size, 106))
    with open("beside.u3d", "wb") as f:
        f.write(header + declarations + rest)


def png(width, height, rows):
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF))
    raw = b"".join(b"\0" + bytes(r) for r in rows)
    return (b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def meshlab(kind):
    """One mesh by MeshLab: its libraries write one U3D in a process."""
    import pymeshlab
    ms = pymeshlab.MeshSet()
    if kind == "sphere":
        # A sphere of 320 triangles.
        ms.create_sphere(subdiv=2)
        ms.save_current_mesh("sphere.u3d")
        ms.save_current_mesh("sphere.obj", save_vertex_normal=False)
    elif kind == "colored":
        # A sphere of 80 triangles, each eighth of it in its own color.
        ms.create_sphere(subdiv=1)
        ms.compute_color_by_function_per_vertex(x="255*(x>0)", y="255*(y>0)", z="255*(z>0)")
        ms.save_current_mesh("colored.u3d", save_vertex_color=True)
        ms.save_current_mesh("colored.obj", save_vertex_color=True, save_vertex_normal=False)
    elif kind == "quad":
        # A quad with a texture, red on its left half and blue on its
        # right.
        with open("quad.png", "wb") as f:
            f.write(png(8, 8, [[255, 0, 0] * 4 + [0, 0, 255] * 4] * 8))
        with open("quad.mtl", "w") as f:
            f.write("newmtl picture\nKd 1 1 1\nmap_Kd quad.png\n")
        with open("quad.obj", "w") as f:
            f.write("mtllib quad.mtl\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n"
                    "vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl picture\n"
                    "f 1/1 2/2 3/3\nf 1/1 3/3 4/4\n")
        ms.load_new_mesh(os.path.abspath("quad.obj"))
        ms.save_current_mesh("quad.u3d", save_wedge_texcoord=True)
    # What MeshLab writes beside it for LaTeX is not kept.
    if os.path.exists(kind + ".tex"):
        os.remove(kind + ".tex")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        meshlab(sys.argv[1])
        sys.exit()
    model()
    sets()
    animated()
    beside()
    try:
        import pymeshlab  # noqa: F401
    except ImportError:
        print("PyMeshLab is not installed: only model.u3d is made")
        sys.exit()
    for kind in ("sphere", "colored", "quad"):
        subprocess.run([sys.executable, __file__, kind], check=True)

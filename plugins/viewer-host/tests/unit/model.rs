use super::*;
use crate::samples;

const SQUARE_OBJ: &[u8] = b"# a square\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1/1 2/2 3/3 -1/4\n";

fn head() -> View {
    View { around: 0.4, above: 0.4, zoom: 1. }
}

/// How many triangles, and how much of a picture they cover.
fn seen(shape: Shape) -> (usize, f32) {
    let ready = draw::Ready::new(shape);
    let picture = ready.draw(head(), 64, 48);
    assert_eq!(picture.pixels.len(), 64 * 48 * 4);
    let covered = picture.pixels.iter().skip(3).step_by(4).filter(|alpha| **alpha > 0).count();
    (ready.count(), covered as f32 / (64. * 48.))
}

fn is_good(shape: Result<Shape, Fail>, triangles: usize) {
    let (count, covered) = seen(shape.ok().unwrap());
    assert_eq!(count, triangles);
    assert!((0.05..0.7).contains(&covered), "{covered}");
}

#[test]
fn stl_as_numbers_and_as_text() {
    is_good(stl::read(&samples::stl()), 4);
    let text =
        b"solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 0 1e0\nendloop\nendfacet";
    is_good(stl::read(text), 1);
    // These two begin like the text, but are numbers.
    let mut numbers = samples::stl();
    numbers[..5].copy_from_slice(b"solid");
    is_good(stl::read(&numbers), 4);
}

#[test]
fn a_model_with_too_many_triangles_is_refused() {
    let mut file = vec![0; 80];
    file.extend((MOST_TRIANGLES as u32 + 1).to_le_bytes());
    file.resize(84 + (MOST_TRIANGLES + 1) * 50, 0);
    assert_eq!(stl::read(&file).err(), Some("too_many_triangles"));
}

#[test]
fn obj_with_areas_of_four_corners() {
    let shape = obj::read(SQUARE_OBJ).ok().unwrap();
    assert_eq!(shape.triangles, [[0, 1, 2], [0, 2, 3]]);
    // What a compiler leaves behind has the same ending.
    assert_eq!(obj::read(&[0x64, 0x86, 0, 0, 1, 2]).err(), Some("no_preview"));
}

#[test]
fn ply_as_text_and_as_numbers() {
    let head = |format: &str| {
        format!(
            "ply\nformat {format} 1.0\ncomment x\nelement vertex 3\nproperty float x\nproperty float y\n\
             property float z\nproperty uchar red\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n"
        )
    };
    is_good(ply::read((head("ascii") + "0 0 0 9\n1 0 0 9\n0 0 1 9\n3 0 1 2\n").as_bytes()), 1);
    let corners = [[0_f32, 0., 0.], [1., 0., 0.], [0., 0., 1.]];
    let (mut little, mut big) = (head("binary_little_endian").into_bytes(), head("binary_big_endian").into_bytes());
    for corner in corners {
        little.extend(corner.iter().flat_map(|side| side.to_le_bytes()));
        big.extend(corner.iter().flat_map(|side| side.to_be_bytes()));
        little.push(9);
        big.push(9);
    }
    little.push(3);
    big.push(3);
    little.extend([0_i32, 1, 2].iter().flat_map(|corner| corner.to_le_bytes()));
    big.extend([0_i32, 1, 2].iter().flat_map(|corner| corner.to_be_bytes()));
    is_good(ply::read(&little), 1);
    is_good(ply::read(&big), 1);
}

fn gltf(uri: &str, size: usize) -> String {
    format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
        "nodes":[{{"children":[1],"translation":[5,0,0]}},{{"mesh":0,"scale":[2,2,2]}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3"}},
                     {{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],
        "bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}}],
        "buffers":[{{"byteLength":{size}{uri}}}]}}"#
    )
}

#[test]
fn gltf_with_its_numbers_inside_or_attached() {
    let mut numbers = Vec::new();
    numbers.extend([0_f32, 0., 0., 1., 0., 0., 0., 1., 0.].iter().flat_map(|side| side.to_le_bytes()));
    numbers.extend([0_u16, 1, 2].iter().flat_map(|corner| corner.to_le_bytes()));
    // The same numbers: 0 is `A`, and `0x3F80` stands at the right place.
    let text = "AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAABAAIA";
    let inside = gltf(&format!(r#","uri":"data:application/octet-stream;base64,{text}""#), 42);
    let shape = gltf::read(inside.as_bytes()).ok().unwrap();
    assert_eq!(shape.points, [[5., 0., 0.], [7., 0., 0.], [5., 2., 0.]]);

    let mut json = gltf("", 42).into_bytes();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut file = [&b"glTF"[..], &[2, 0, 0, 0, 0, 0, 0, 0], &(json.len() as u32).to_le_bytes(), b"JSON"].concat();
    file.extend(json);
    file.extend((numbers.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(numbers);
    is_good(gltf::read(&file), 1);

    assert_eq!(gltf::read(gltf(r#","uri":"model.bin""#, 42).as_bytes()).err(), Some("needs_other_files"));
}

/// A zip file with one unpacked file in it.
fn zip(name: &str, text: &str) -> Vec<u8> {
    let sizes = [(text.len() as u32).to_le_bytes(); 2].concat();
    let name_size = (name.len() as u16).to_le_bytes();
    let mut file =
        [b"PK\x03\x04", &[0; 14][..], &sizes, &name_size, &[0; 2], name.as_bytes(), text.as_bytes()].concat();
    let start = file.len() as u32;
    file.extend([b"PK\x01\x02", &[0; 16][..], &sizes, &name_size, &[0; 16], name.as_bytes()].concat());
    file.extend([b"PK\x05\x06", &[0; 4][..], &[1, 0, 1, 0], &[0; 4], &start.to_le_bytes(), &[0; 2]].concat());
    file
}

#[test]
fn threemf_with_parts_in_their_places() {
    let model = r#"<?xml version="1.0"?><!-- <object id="9"> --><model unit="millimeter"><resources>
        <object id="1"><mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="0" z="1"/>
        </vertices><triangles><triangle v1="0" v2="1" v3="2"/></triangles></mesh></object>
        <object id="2"><components><component objectid="1" transform="1 0 0 0 1 0 0 0 1 10 0 0"/></components></object>
        </resources><build><item objectid="2" transform="2 0 0 0 2 0 0 0 2 0 0 3"/></build></model>"#;
    let shape = threemf::read(&zip("3D/3dmodel.model", model)).ok().unwrap();
    assert_eq!(shape.points, [[20., 0., 3.], [22., 0., 3.], [20., 0., 5.]]);
    is_good(Ok(shape), 1);
}

#[test]
fn turning_and_zooming_changes_the_picture() {
    let ready = draw::Ready::new(stl::read(&samples::stl()).ok().unwrap());
    let front = ready.draw(head(), 80, 80).pixels;
    assert!(front == ready.draw(head(), 80, 80).pixels);
    assert!(front != ready.draw(View { around: 1.5, ..head() }, 80, 80).pixels);
    assert!(front != ready.draw(View { zoom: 2., ..head() }, 80, 80).pixels);
    // From very near, and with values that make no sense.
    for wrong in [f32::NAN, f32::INFINITY, -1e30, 1e30] {
        ready.draw(View { around: wrong, above: wrong, zoom: wrong }, 33, 7);
    }
}

#[test]
fn cut_and_random_files_never_panic() {
    let mut files: Vec<Vec<u8>> =
        vec![samples::stl(), SQUARE_OBJ.to_vec(), gltf("", 42).into(), zip("a.model", "<object id='1'>")];
    files.extend((1..60).map(|seed| samples::random(seed, 500)));
    for file in files {
        for cut in (0..file.len()).step_by(7) {
            for read in [stl::read, obj::read, ply::read, gltf::read, threemf::read] {
                if let Ok(shape) = read(&file[..cut]) {
                    assert!(shape.triangles.len() < 100);
                }
            }
        }
    }
}

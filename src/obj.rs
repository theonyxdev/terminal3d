//! Models from files: Wavefront .obj (corners and faces) with colours from its .mtl.
use crate::math::V3;
use crate::mesh::Mesh;

/// Reads a Wavefront .obj file: `v x y z` lines are corners, `f a b c ...` lines are faces
/// (a face with more corners is cut into triangles). Texture and normal indices are ignored.
/// Colours: `mtllib` names a .mtl file next to the model, `usemtl` picks one of its materials, `Kd r g b` is its colour.
pub fn load_obj(path: &str) -> Result<Mesh, String> {
    let text = std::fs::read_to_string(path).map_err(|e| match e.kind() {
        // our own words: the system's message comes in the system's language
        std::io::ErrorKind::NotFound => format!("{path}: no such file"),
        std::io::ErrorKind::InvalidData => format!("{path}: not a text file"),
        _ => format!("{path}: {e}"),
    })?;
    let (mut verts, mut tris, mut colors) = (Vec::new(), Vec::new(), Vec::new());
    let (mut palette, mut paint) = (std::collections::HashMap::new(), None::<V3>);
    for (n, line) in text.lines().enumerate() {
        let mut words = line.split_whitespace();
        let bad = || format!("{path}:{}: cannot read «{}»", n + 1, line.trim());
        match words.next() {
            Some("v") => {
                let xyz: Vec<f32> = words.take(3).map(|w| w.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
                if xyz.len() < 3 {
                    return Err(bad());
                }
                verts.push([xyz[0], xyz[1], xyz[2]]);
            }
            Some("f") => {
                let mut face = Vec::new();
                for w in words {
                    let i: i64 = w.split('/').next().unwrap_or("").parse().map_err(|_| bad())?;
                    // 1 is the first corner of the file, -1 the last one read so far
                    face.push(if i > 0 { i - 1 } else { verts.len() as i64 + i });
                }
                for k in 1..face.len().saturating_sub(1) {
                    tris.push([face[0], face[k], face[k + 1]]);
                    colors.push(paint);
                }
            }
            Some("mtllib") => {
                let file = std::path::Path::new(path).with_file_name(line.trim()[6..].trim());
                palette.extend(read_mtl(&file)); // a missing .mtl is not an error: the model is coloured by position
            }
            Some("usemtl") => paint = Some(palette.get(line.trim()[6..].trim()).copied().unwrap_or([0.7; 3])),
            _ => {}
        }
    }
    if tris.is_empty() {
        return Err(format!("{path}: no faces"));
    }
    let tris = tris
        .into_iter()
        .map(|t| t.map(|i| usize::try_from(i).ok().filter(|&i| i < verts.len())))
        .map(|[a, b, c]| Some([a?, b?, c?]))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| format!("{path}: a face points to a missing corner"))?;
    let name = std::path::Path::new(path).file_stem().map_or(path.into(), |s| s.to_string_lossy().into_owned());
    // colours only if the whole model has them
    let colors = colors.into_iter().collect::<Option<Vec<V3>>>().unwrap_or_default();
    Ok(Mesh { name, verts, tris, colors }.centred())
}

/// Material name -> its diffuse colour (`newmtl name`, then `Kd r g b`).
fn read_mtl(file: &std::path::Path) -> Vec<(String, V3)> {
    let mut out = Vec::new();
    let Ok(text) = std::fs::read_to_string(file) else { return out };
    let mut name = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(n) = line.strip_prefix("newmtl ") {
            name = Some(n.trim().to_string());
        } else if let (Some(kd), Some(n)) = (line.strip_prefix("Kd "), &name) {
            let rgb: Vec<f32> = kd.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            if let [r, g, b, ..] = rgb[..] {
                out.push((n.clone(), [r, g, b]));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(text: &str) -> Result<Mesh, String> {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("terminal3d-test-{}-{n}.obj", std::process::id()));
        std::fs::write(&path, text).unwrap();
        let mesh = load_obj(path.to_str().unwrap());
        std::fs::remove_file(path).unwrap();
        mesh
    }

    #[test]
    fn faces_of_any_size_become_triangles() {
        let m = obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nf 1 2 3 4\nf 1 2 5\n").unwrap();
        assert_eq!(m.tris, vec![[0, 1, 2], [0, 2, 3], [0, 1, 4]]);
    }

    #[test]
    fn texture_normal_and_negative_indices() {
        let m = obj("v 0 0 0\nv 2 0 0\nv 0 2 0\nvt 0 0\nvn 0 0 1\nf -3/1/1 -2//1 -1/1\n").unwrap();
        assert_eq!(m.tris, vec![[0, 1, 2]]);
    }

    #[test]
    fn model_is_centred_and_fits_minus_one_to_one() {
        let m = obj("v 10 10 10\nv 14 10 10\nv 10 12 10\nf 1 2 3\n").unwrap();
        assert_eq!(m.verts, vec![[-1.0, -0.5, 0.0], [1.0, -0.5, 0.0], [-1.0, 0.5, 0.0]]);
    }

    #[test]
    fn colours_come_from_the_mtl_next_to_the_model() {
        let mtl = std::env::temp_dir().join(format!("terminal3d-test-{}.mtl", std::process::id()));
        std::fs::write(&mtl, "newmtl skin\nKd 0.9 0.7 0.6\n\nnewmtl gold\nKd 1 0.68 0.22\n").unwrap();
        let name = mtl.file_name().unwrap().to_string_lossy();
        let shape = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n";
        let m = obj(&format!("mtllib {name}\n{shape}usemtl gold\nf 1 2 3\nusemtl skin\nf 1 3 4\nusemtl nope\nf 1 2 4\n"));
        std::fs::remove_file(mtl).unwrap();
        assert_eq!(m.unwrap().colors, vec![[1.0, 0.68, 0.22], [0.9, 0.7, 0.6], [0.7; 3]]);
        // a face before any usemtl, or no .mtl at all: no colours, the model is coloured by position as before
        assert!(obj(&format!("{shape}f 1 2 3\nusemtl gold\nf 1 3 4\n")).unwrap().colors.is_empty());
        assert!(obj(&format!("mtllib missing.mtl\n{shape}f 1 2 3\n")).unwrap().colors.is_empty());
    }

    #[test]
    fn broken_files_are_errors_not_crashes() {
        assert!(obj("v 0 0 0\nf 1 2 3\n").unwrap_err().contains("missing corner"));
        assert!(obj("v 0 0\n").unwrap_err().contains("cannot read"));
        assert!(obj("# nothing\n").unwrap_err().contains("no faces"));
        assert!(load_obj("no/such/file.obj").unwrap_err().contains("no such file"));
    }

    #[test]
    fn example_model_loads() {
        let m = load_obj(concat!(env!("CARGO_MANIFEST_DIR"), "/models/pyramid.obj")).unwrap();
        assert_eq!((m.verts.len(), m.tris.len()), (5, 6));
    }
}

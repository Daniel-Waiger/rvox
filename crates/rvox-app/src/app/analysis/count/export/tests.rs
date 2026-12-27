//! The id volume of picked and of classified objects goes to files and comes back.

use super::*;
use rvox_core::{Block, Dims, VoxelBox};
use rvox_count::{CountSettings, count_from_labels};
use rvox_labels::DenseWriter;
use std::path::Path;

const DIMS: Dims = Dims::new(24, 16, 12);

/// Two boxes of the particle class (label value 2): 4 x 4 x 4 and 3 x 3 x 2 voxels.
fn labels(path: &Path) -> Vec<u8> {
    let mut data = vec![1u8; DIMS.voxels()];
    for (origin, size) in [([2u32, 3, 4], [4u32, 4, 4]), ([15, 8, 2], [3, 3, 2])] {
        for z in origin[2]..origin[2] + size[2] {
            for y in origin[1]..origin[1] + size[1] {
                for x in origin[0]..origin[0] + size[0] {
                    data[(x + DIMS.x * (y + DIMS.y * z)) as usize] = 2;
                }
            }
        }
    }
    let size = DIMS.as_array();
    let mut writer = DenseWriter::<u8>::create(path, DIMS).unwrap();
    writer.write_tile(VoxelBox::new([0; 3], size), &Block { size, data: data.clone() }).unwrap();
    writer.finish().unwrap();
    data
}

fn read_tiff(folder: &Path) -> Vec<u32> {
    let mut all = Vec::new();
    for z in 0..DIMS.z {
        let picture = image::open(folder.join(format!("slice_{z:04}.tif"))).unwrap();
        assert!(matches!(picture, image::DynamicImage::ImageLuma16(_)), "16 bits");
        all.extend(picture.into_luma16().into_raw().into_iter().map(u32::from));
    }
    all
}

#[test]
fn the_volume_holds_the_ids_of_the_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("labels.rvseg");
    let data = labels(&path);
    let volume = Volume::from_u8(DIMS, [2.0, 2.0, 2.0], data.iter().map(|&v| v * 100).collect()).unwrap();
    let mut settings = CountSettings::for_object(8.0, 2.0, 1);
    settings.split = None;
    let counted = count_from_labels(&path, &volume, &settings, &CancelToken::new(), None).unwrap();
    let objects = counted.table.objects().to_vec();
    assert_eq!(objects.len(), 2);
    let spec = |format| Spec {
        folder: dir.path().to_path_buf(),
        format,
        volume: volume.clone(),
        objects: objects.clone(),
        table: rvox_objects::objects_to_csv_with(&objects, &settings.limit_columns()),
        limits: settings.limit_columns(),
        counted_by: "classifier demo v1".into(),
        voxels: Voxels::Labels { path: path.clone(), settings },
    };
    let done = export(spec(ExportFormat::TiffSlices), &CancelToken::new(), &Steps::default()).unwrap();
    assert_eq!((done.bits, done.files, done.bytes), (16, 12, 2 * DIMS.voxels() as u64));
    assert!(!done.folder.join(super::super::super::export_folder::MARKER_FILE).exists());
    let ids = read_tiff(&done.folder.join("id-map"));
    // Exactly the voxels of the particle class have an id, and each id has the voxels of its row.
    assert!(ids.iter().zip(&data).all(|(&id, &v)| (id != 0) == (v == 2)));
    for o in &objects {
        assert_eq!(ids.iter().filter(|&&id| id == o.id).count() as u64, o.voxels);
    }
    let table = std::fs::read_to_string(done.folder.join(TABLE_FILE)).unwrap();
    assert!(table.starts_with("id,class,state,") && table.contains("limit_min_sphericity") && table.lines().count() == 3);
    let info: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(done.folder.join(INFO_FILE)).unwrap()).unwrap();
    assert_eq!((info["bits_per_voxel"].as_u64(), info["objects"].as_u64()), (Some(16), Some(2)));
    assert!(!info.to_string().contains(&dir.path().display().to_string()));

    // NRRD goes into the next folder; its data are the same ids.
    let nrrd = export(spec(ExportFormat::Nrrd), &CancelToken::new(), &Steps::default()).unwrap();
    assert!(nrrd.folder.ends_with("objects-volume-2"), "{:?}", nrrd.folder);
    let bytes = std::fs::read(nrrd.folder.join("id-map.nrrd")).unwrap();
    let body = &bytes[bytes.len() - 2 * DIMS.voxels()..];
    assert!(String::from_utf8_lossy(&bytes[..bytes.len() - body.len()]).contains("type: uint16"));
    let again: Vec<u32> = body.chunks_exact(2).map(|b| u32::from(u16::from_le_bytes([b[0], b[1]]))).collect();
    assert_eq!(again, ids);

    // A cancelled export leaves nothing.
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(export(spec(ExportFormat::TiffSlices), &cancel, &Steps::default()), Err(Error::Cancelled)));
    assert!(!dir.path().join("objects-volume-3").exists());
}

#[test]
fn many_objects_need_32_bits() {
    let mut o = rvox_core::ObjectRecord {
        id: 65_535,
        class: "particle".into(),
        state: rvox_core::ObjectState::Found,
        voxels: 1,
        volume_um3: 8.0,
        bbox: VoxelBox::new([1, 0, 0], [1, 1, 1]),
        centroid_vox: [1.5, 0.5, 0.5],
        centroid_um: [3.0, 1.0, 1.0],
        equiv_diameter_um: 2.5,
        sphericity: 1.0,
        elongation: 1.0,
        mean: 1.0,
        min: 1,
        max: 1,
        confidence: 1.0,
        count: 1,
        region: String::new(),
        border: rvox_core::BorderNote::Inside,
    };
    assert_eq!(bits_for(std::slice::from_ref(&o)), 16);
    o.id = 65_536;
    assert_eq!(bits_for(std::slice::from_ref(&o)), 32);
    let dir = tempfile::tempdir().unwrap();
    let volume = Volume::from_u8(Dims::new(4, 1, 1), [2.0; 3], vec![0; 4]).unwrap();
    let spec = Spec {
        folder: dir.path().to_path_buf(),
        format: ExportFormat::Nrrd,
        volume,
        objects: vec![o],
        table: String::new(),
        limits: Vec::new(),
        counted_by: "picked by hand".into(),
        voxels: Voxels::Picks(vec![vec![[0, 0, 1, 2]]]),
    };
    let done = export(spec, &CancelToken::new(), &Steps::default()).unwrap();
    assert_eq!(done.bits, 32);
    let bytes = std::fs::read(done.folder.join("id-map.nrrd")).unwrap();
    assert_eq!(bytes[bytes.len() - 12..bytes.len() - 8], 65_536u32.to_le_bytes());
}

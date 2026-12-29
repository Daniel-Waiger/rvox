//! A count from a bit mask gives the same table as a count from a label file of the same voxels.

use rvox_core::{BitMask, CancelToken, Dims, Volume, VoxelBox};
use rvox_count::{CountSettings, count_from_labels, count_from_mask, write_mask_labels};
use rvox_labels::{DenseReader, DenseWriter};

#[test]
fn a_mask_counts_as_a_label_file_does() {
    // Three cubes of 6 voxels, one of them across the border of two blocks.
    let dims = Dims::new(80, 40, 40);
    let mut mask = BitMask::new(dims);
    let mut data = vec![20u8; dims.voxels()];
    for origin in [[5, 5, 5], [37, 20, 20], [65, 30, 8]] {
        for z in origin[2]..origin[2] + 6 {
            for y in origin[1]..origin[1] + 6 {
                for x in origin[0]..origin[0] + 6 {
                    mask.set(x, y, z, true);
                    data[dims.index(x, y, z)] = 200;
                }
            }
        }
    }
    let volume = Volume::from_u8(dims, [2.0; 3], data).unwrap();
    let mut settings = CountSettings::for_object(14.0, 2.0, 0);
    settings.tiling.block = [40, 40, 40];
    let cancel = CancelToken::new();
    let from_mask = count_from_mask(&mask, &volume, &settings, &cancel, None).unwrap();
    assert_eq!(from_mask.table.summary().total, 3);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mask.rvseg");
    let whole = VoxelBox::of_dims(dims);
    let mut labels = mask.block_u8(whole).unwrap();
    // Class index 0 is the label value 1.
    labels.data.iter_mut().for_each(|v| *v = u8::from(*v != 0));
    let mut writer = DenseWriter::<u8>::create(&path, dims).unwrap();
    writer.write_tile(whole, &labels).unwrap();
    writer.finish().unwrap();
    let from_labels = count_from_labels(&path, &volume, &settings, &cancel, None).unwrap();
    assert_eq!(from_mask.table.objects(), from_labels.table.objects());
    assert_eq!(from_mask.tiling_line, from_labels.tiling_line);
    // The label file that the program writes for the mask holds the same voxels.
    write_mask_labels(&mask, &path, &cancel, None).unwrap();
    assert_eq!(DenseReader::<u8>::open(&path).unwrap().read_box(whole).unwrap(), labels);

    // A mask of another size and settings with a specimen class are refused.
    assert!(count_from_mask(&BitMask::new(Dims::new(8, 8, 8)), &volume, &settings, &cancel, None).is_err());
    settings.specimen_class = Some(1);
    assert!(count_from_mask(&mask, &volume, &settings, &cancel, None).is_err());
}

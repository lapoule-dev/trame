# The corpus read by both engines

- Manifest: `manifest.tsv`
- Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`
- Files named: 303
- Types: 125

Each file is checked by both engines. `whole`: the description reads every
byte. `part: N`: it reads N bytes, fewer than the file holds. `no match`: the
file is not what the description says. `gave up`: the engine stopped before
it could tell. `not run`: says why.

"Agree" says whether the two answers are the same. "Data" compares the
JSON the two engines write, for a file that matches and is at most 1 MiB:
`same`, `differs`, `none` with the reason when neither writes it, `-` when
there is nothing to compare.

In the table of types, a file on which the engines disagree counts under
"Disagree" only, and one they did not both read under "Not read".
"Unread" is the number of instances the parser of the type leaves out, `-`
when there is no parser.

## Totals

| | Reference | Compiled |
|---|---:|---:|
| Read whole | 105 | 105 |
| Read in part | 92 | 92 |
| Does not match | 29 | 29 |
| Gave up | 1 | 1 |
| Not run: file missing or differing | 0 | 0 |
| Not run: description missing or unreadable | 26 | 26 |
| Not run: description refused | 50 | 50 |
| Not run: not compiled | 0 | 0 |

- Engines agree: 227 of 227 files both ran on
- Data: 188 same, 0 differ, 0 not written, 9 over 1 MiB

## Types

| Type | Files | Whole | In part | No match | Not read | Disagree | Unread |
|---|---:|---:|---:|---:|---:|---:|---:|
| `3d/gltf_binary.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `archive/android_bootldr_huawei.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `archive/android_sparse.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| `archive/cpio_old_le.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| `archive/gzip.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `archive/lzh.ksy` | 3 | 1 | 0 | 2 | 0 | 0 | 0 |
| `archive/mozilla_mar.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 |
| `archive/nix_nar.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `archive/rar.ksy` | 3 | 1 | 0 | 2 | 0 | 0 | 0 |
| `archive/rpm.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `archive/xar.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `archive/zchunk.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `archive/zip.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 |
| `common/riff.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 1 |
| `common/utf16_with_bom.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| `common/utf8_string.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `database/dbf.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `database/gettext_mo.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `database/sqlite3.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 |
| `executable/android_nanoapp_header.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `executable/dex.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 4 |
| `executable/dos_mz.ksy` | 2 | 0 | 1 | 1 | 0 | 0 | 0 |
| `executable/elf.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 7 |
| `executable/java_class.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - |
| `executable/mach_o.ksy` | 3 | 1 | 1 | 1 | 0 | 0 | 2 |
| `executable/mach_o_fat.ksy` | 3 | 0 | 1 | 2 | 0 | 0 | 2 |
| `executable/microsoft_pe.ksy` | 3 | 0 | 2 | 1 | 0 | 0 | 1 |
| `executable/python_pyc_27.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 |
| `executable/swf.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `filesystem/amlogic_emmc_partitions.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `filesystem/apm_partition_table.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `filesystem/cramfs.ksy` | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| `filesystem/ext2.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 1 |
| `filesystem/gpt_partition_table.ksy` | 3 | 0 | 2 | 1 | 0 | 0 | 0 |
| `filesystem/iso9660.ksy` | 1 | 0 | 0 | 0 | 1 | 0 | 0 |
| `filesystem/luks.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `filesystem/lvm2.ksy` | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| `filesystem/mbr_partition_table.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 |
| `filesystem/vfat.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 1 |
| `filesystem/vmware_vmdk.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 |
| `filesystem/zx_spectrum_tap.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `firmware/ines.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 |
| `firmware/uf2.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - |
| `font/grub2_font.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `font/pcf_font.ksy` | 3 | 0 | 0 | 3 | 0 | 0 | 3 |
| `font/ttf.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 |
| `game/allegro_dat.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `game/doom_wad.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `game/minecraft_nbt.ksy` | 3 | 1 | 0 | 2 | 0 | 0 | 0 |
| `game/quake2_md2.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `game/quake_mdl.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 |
| `geospatial/shapefile_index.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `geospatial/shapefile_main.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `hardware/dtb.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `hardware/edid.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `image/bmp.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `image/dicom.ksy` | 2 | 1 | 0 | 1 | 0 | 0 | 0 |
| `image/exif.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 2 |
| `image/gif.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `image/gimp_brush.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `image/icc_4.ksy` | 3 | 1 | 1 | 1 | 0 | 0 | 1 |
| `image/ico.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `image/jpeg.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 2 |
| `image/nitf.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - |
| `image/pcx.ksy` | 3 | 0 | 2 | 1 | 0 | 0 | 0 |
| `image/pcx_dcx.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `image/pif.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `image/png.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `image/psx_tim.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 |
| `image/tga.ksy` | 3 | 0 | 2 | 1 | 0 | 0 | 0 |
| `image/webp.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `image/wmf.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `image/xwd.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `log/glibc_utmp.ksy` | 2 | 1 | 0 | 1 | 0 | 0 | 0 |
| `log/systemd_journal.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `log/windows_evt_log.ksy` | 1 | 0 | 0 | 1 | 0 | 0 | 0 |
| `machine_code/code_6502.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `macos/ds_store.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 1 |
| `macos/resource_fork.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 |
| `media/au.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `media/avi.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 |
| `media/blender_blend.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 |
| `media/creative_voice_file.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `media/id3v1_1.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `media/id3v2_3.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 |
| `media/id3v2_4.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `media/magicavoxel_vox.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `media/ogg.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `media/quicktime_mov.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `media/standard_midi_file.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `media/tracker_modules/fasttracker_xm_module.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `media/tracker_modules/s3m.ksy` | 3 | 0 | 1 | 2 | 0 | 0 | 0 |
| `media/vp8_duck_ivf.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `media/stl.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `media/wav.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| `ml/gguf.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - |
| `network/bitcoin_transaction.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `network/dns_packet.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| `network/ethernet_frame.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `network/ipv4_packet.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `network/ipv6_packet.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `network/microsoft_network_monitor_v2.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 |
| `network/rtp_packet.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `network/tcp_segment.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 |
| `network/udp_datagram.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `network/pcap.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `security/efivar_signature_list.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `security/openpgp_message.ksy` | 1 | 0 | 0 | 0 | 1 | 0 | - |
| `serialization/asn1/asn1_der.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `serialization/bson.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `serialization/chrome_pak.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 |
| `serialization/google_protobuf.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - |
| `serialization/microsoft_cfb.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 |
| `serialization/msgpack.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `serialization/python_pickle.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 |
| `text/base64` | 5 | 0 | 0 | 0 | 5 | 0 | - |
| `text/c` | 4 | 0 | 0 | 0 | 4 | 0 | - |
| `text/csv` | 5 | 0 | 0 | 0 | 5 | 0 | - |
| `text/json` | 5 | 0 | 0 | 0 | 5 | 0 | - |
| `text/plain` | 4 | 0 | 0 | 0 | 4 | 0 | - |
| `text/yaml` | 3 | 0 | 0 | 0 | 3 | 0 | - |
| `windows/regf.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |
| `windows/windows_lnk_file.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `windows/windows_minidump.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 |
| `windows/windows_resource_file.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 |

## Files

| Type | File | Size | Reference | Compiled | Agree | Data |
|---|---|---:|---|---|---|---|
| `3d/gltf_binary.ksy` | `test/models/glTF2/BoxBadNormals-glTF-Binary/BoxBadNormals.glb` | 1924 | whole | whole | yes | same |
| `3d/gltf_binary.ksy` | `test/models/glTF2/BoxTextured-glTF-Binary/BoxTextured.glb` | 4696 | whole | whole | yes | same |
| `3d/gltf_binary.ksy` | `test/models/glTF2/2CylinderEngine-glTF-Binary/2CylinderEngine.glb` | 1838084 | whole | whole | yes | over 1 MiB |
| `archive/android_bootldr_huawei.ksy` | `archive/android_bootldr_huawei/bootloader-angler-shortened.img` | 1584 | part: 1356 | part: 1356 | yes | same |
| `archive/android_sparse.ksy` | `archive/android_sparse/extended-headers.img` | 1128 | whole | whole | yes | same |
| `archive/android_sparse.ksy` | `archive/android_sparse/fill-4k-zeros.img` | 44 | whole | whole | yes | same |
| `archive/cpio_old_le.ksy` | `test_data/syslog.bin.cpio` | 1536 | whole | whole | yes | same |
| `archive/cpio_old_le.ksy` | `fixture/fixture-bin.cpio` | 512 | whole | whole | yes | same |
| `archive/gzip.ksy` | `gzip.gz` | 20 | whole | whole | yes | same |
| `archive/gzip.ksy` | `gzip-name.gz` | 22 | whole | whole | yes | same |
| `archive/gzip.ksy` | `format/gzip/testdata/flags.gz` | 54 | whole | whole | yes | same |
| `archive/lzh.ksy` | `test/archives/lha213/lh0.lzh` | 6865 | whole | whole | yes | same |
| `archive/lzh.ksy` | `test/archives/lha213/lh5.lzh` | 7037 | no match | no match | yes | - |
| `archive/lzh.ksy` | `test/archives/lha255e/subdir.lzh` | 72 | no match | no match | yes | - |
| `archive/mozilla_mar.ksy` | `tests/test-bz2.mar` | 1201 | part: 392 | part: 392 | yes | same |
| `archive/mozilla_mar.ksy` | `tests/test-xz.mar` | 1056 | part: 128 | part: 128 | yes | same |
| `archive/nix_nar.ksy` | `src/libutil-tests/data/nars/regular-one-byte-zero-padding.nar` | 120 | not run: description refused: expr/bytes: max, expr/bytes: size, valid/on a structure | not run: description refused: expr/bytes: max, expr/bytes: size, valid/on a structure | - | - |
| `archive/nix_nar.ksy` | `src/libutil-tests/fuzz/data/nars/simple.nar` | 856 | not run: description refused: expr/bytes: max, expr/bytes: size, valid/on a structure | not run: description refused: expr/bytes: max, expr/bytes: size, valid/on a structure | - | - |
| `archive/nix_nar.ksy` | `src/libutil-tests/fuzz/data/nars/case.nar` | 2416 | not run: description refused: expr/bytes: max, expr/bytes: size, valid/on a structure | not run: description refused: expr/bytes: max, expr/bytes: size, valid/on a structure | - | - |
| `archive/rar.ksy` | `rar14.rar` | 29 | no match | no match | yes | - |
| `archive/rar.ksy` | `rar4.rar` | 53 | whole | whole | yes | same |
| `archive/rar.ksy` | `rar5.rar` | 65 | no match | no match | yes | - |
| `archive/rpm.ksy` | `archive/rpm/hardlinks-ghosts-v4.rpm` | 7829 | not run: description refused: expr/element of an array | not run: description refused: expr/element of an array | - | - |
| `archive/rpm.ksy` | `archive/rpm/hardlinks-ghosts-v6.rpm` | 7492 | not run: description refused: expr/element of an array | not run: description refused: expr/element of an array | - | - |
| `archive/rpm.ksy` | `tests/data/RPMS/hello-1.0-1.x86_64.rpm-v3` | 4374 | not run: description refused: expr/element of an array | not run: description refused: expr/element of an array | - | - |
| `archive/xar.ksy` | `archive/xar/md5-dir.xar` | 354 | not run: description refused: process/zlib | not run: description refused: process/zlib | - | - |
| `archive/xar.ksy` | `archive/xar/nocksum-dir.xar` | 299 | not run: description refused: process/zlib | not run: description refused: process/zlib | - | - |
| `archive/xar.ksy` | `archive/xar/sha1-file-nocomp.xar` | 479 | not run: description refused: process/zlib | not run: description refused: process/zlib | - | - |
| `archive/zchunk.ksy` | `archive/zchunk/mini-dict.zck` | 280 | not run: description refused: expr/array: size, expr/cast, expr/element of an array, valid/on a structure | not run: description refused: expr/array: size, expr/cast, expr/element of an array, valid/on a structure | - | - |
| `archive/zchunk.ksy` | `archive/zchunk/mini-uncomp-cksums.zck` | 308 | not run: description refused: expr/array: size, expr/cast, expr/element of an array, valid/on a structure | not run: description refused: expr/array: size, expr/cast, expr/element of an array, valid/on a structure | - | - |
| `archive/zchunk.ksy` | `archive/zchunk/mini-dict.zhr` | 202 | not run: description refused: expr/array: size, expr/cast, expr/element of an array, valid/on a structure | not run: description refused: expr/array: size, expr/cast, expr/element of an array, valid/on a structure | - | - |
| `archive/zip.ksy` | `zip.zip` | 22 | whole | whole | yes | same |
| `archive/zip.ksy` | `src/archive/zip/testdata/test.zip` | 1170 | no match | no match | yes | - |
| `archive/zip.ksy` | `src/archive/zip/testdata/winxp.zip` | 412 | whole | whole | yes | same |
| `common/riff.ksy` | `wav.wav` | 44 | whole | whole | yes | same |
| `common/riff.ksy` | `AudioVideoInterleave.avi` | 5686 | whole | whole | yes | same |
| `common/riff.ksy` | `webp.webp` | 26 | whole | whole | yes | same |
| `common/utf16_with_bom.ksy` | `fixture/fixture-utf16-be-bom.xml` | 200 | whole | whole | yes | same |
| `common/utf16_with_bom.ksy` | `fixture/fixture-utf16-le-bom.xml` | 202 | whole | whole | yes | same |
| `common/utf8_string.ksy` | `Lib/test/cjkencodings/big5-utf8.txt` | 564 | whole | whole | yes | same |
| `common/utf8_string.ksy` | `Lib/test/cjkencodings/euc_kr-utf8.txt` | 586 | whole | whole | yes | same |
| `common/utf8_string.ksy` | `Lib/test/cjkencodings/gbk-utf8.txt` | 1043 | whole | whole | yes | same |
| `database/dbf.ksy` | `autotest/cpp/data/poly.dbf` | 529 | not run: description refused: expr/array: size, expr/element of an array | not run: description refused: expr/array: size, expr/element of an array | - | - |
| `database/dbf.ksy` | `autotest/gdrivers/data/miramon/normal/2x3_6_categs.dbf` | 409 | not run: description refused: expr/array: size, expr/element of an array | not run: description refused: expr/array: size, expr/element of an array | - | - |
| `database/dbf.ksy` | `autotest/gcore/data/gtiff/testrat.tif.vat.dbf` | 890 | not run: description refused: expr/array: size, expr/element of an array | not run: description refused: expr/array: size, expr/element of an array | - | - |
| `database/gettext_mo.ksy` | `Lib/test/test_tools/msgfmt_data/fuzzy.mo` | 40 | part: 28 | part: 28 | yes | same |
| `database/gettext_mo.ksy` | `Lib/test/test_tools/msgfmt_data/general.mo` | 723 | part: 28 | part: 28 | yes | same |
| `database/gettext_mo.ksy` | `ext/gettext/tests/locale/en_US.UTF-8/LC_MESSAGES/messages.mo` | 201 | part: 28 | part: 28 | yes | same |
| `database/sqlite3.ksy` | `autotest/ogr/data/sqlite/first_geometry_null.db` | 24576 | part: 118 | part: 118 | yes | same |
| `database/sqlite3.ksy` | `test_data/firefox/downloads.sqlite` | 2048 | part: 110 | part: 110 | yes | same |
| `database/sqlite3.ksy` | `ChinookDatabase/DataSources/Chinook_Sqlite.sqlite` | 1007616 | part: 114 | part: 114 | yes | same |
| `executable/android_nanoapp_header.ksy` | `executable/android_nanoapp_header/imu_cal.napp_header` | 40 | whole | whole | yes | same |
| `executable/dex.ksy` | `tests/data/APK/FieldsTest.dex` | 940 | part: 112 | part: 112 | yes | same |
| `executable/dex.ksy` | `tests/data/APK/FillArrays.dex` | 884 | part: 112 | part: 112 | yes | same |
| `executable/dex.ksy` | `tests/data/APK/Test.dex` | 552 | part: 112 | part: 112 | yes | same |
| `executable/dos_mz.ksy` | `dosexecutable.exe` | 64 | no match | no match | yes | - |
| `executable/dos_mz.ksy` | `newexecutable.exe` | 1462 | part: 128 | part: 128 | yes | same |
| `executable/elf.ksy` | `executable/elf/small.o` | 76 | part: 52 | part: 52 | yes | same |
| `executable/elf.ksy` | `executable/elf/hello_world.out` | 996 | part: 64 | part: 64 | yes | same |
| `executable/elf.ksy` | `executable/elf/elf-NetBSD-x86_64-echo` | 9552 | part: 64 | part: 64 | yes | same |
| `executable/java_class.ksy` | `executable/java_class/LongType.class` | 278 | not run: description refused: expr/cast, expr/element of an array | not run: description refused: expr/cast, expr/element of an array | - | - |
| `executable/java_class.ksy` | `java-class.class` | 122 | not run: description refused: expr/cast, expr/element of an array | not run: description refused: expr/cast, expr/element of an array | - | - |
| `executable/mach_o.ksy` | `macho` | 4096 | part: 300 | part: 300 | yes | same |
| `executable/mach_o.ksy` | `macho-ml` | 164 | whole | whole | yes | same |
| `executable/mach_o.ksy` | `format/apple/macho/testdata/darwin_aarch64/a_dynamic` | 50038 | no match | no match | yes | - |
| `executable/mach_o_fat.ksy` | `executable/mach_o_fat/MachO-iOS-armv7-armv7s-arm64-Helloworld` | 306240 | part: 68 | part: 68 | yes | same |
| `executable/mach_o_fat.ksy` | `format/apple/macho/testdata/darwin_fat/a_dynamic` | 115574 | no match | no match | yes | - |
| `executable/mach_o_fat.ksy` | `format/apple/macho/testdata/darwin_fat/a_static` | 115573 | no match | no match | yes | - |
| `executable/microsoft_pe.ksy` | `portableexecutable.exe` | 268 | no match | no match | yes | - |
| `executable/microsoft_pe.ksy` | `src/debug/pe/testdata/gcc-amd64-mingw-exec` | 273083 | part: 64 | part: 64 | yes | same |
| `executable/microsoft_pe.ksy` | `test_data/test_pe.exe` | 3072 | part: 64 | part: 64 | yes | same |
| `executable/python_pyc_27.ksy` | `test/bytecode_2.7/01_dead_code.pyc` | 275 | whole | whole | yes | same |
| `executable/python_pyc_27.ksy` | `test/bytecode_2.7/02_complex.pyc` | 144 | part: 58 | part: 58 | yes | same |
| `executable/python_pyc_27.ksy` | `test/bytecode_2.7/05_24_float.pyc` | 269 | part: 65 | part: 65 | yes | same |
| `executable/swf.ksy` | `flash.swf` | 140 | not run: description refused: process/zlib | not run: description refused: process/zlib | - | - |
| `executable/swf.ksy` | `ext/standard/tests/image/test4pix.swf` | 609 | not run: description refused: process/zlib | not run: description refused: process/zlib | - | - |
| `executable/swf.ksy` | `ext/standard/tests/image/200x100.swf` | 71 | not run: description refused: process/zlib | not run: description refused: process/zlib | - | - |
| `filesystem/amlogic_emmc_partitions.ksy` | `filesystem/amlogic_emmc_partitions/amlogic-s905y2.bin` | 1304 | part: 744 | part: 744 | yes | same |
| `filesystem/apm_partition_table.ksy` | `test_data/apm.dmg` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB |
| `filesystem/cramfs.ksy` | `tests/inputs/cramfs.bin` | 4096 | no match | no match | yes | - |
| `filesystem/ext2.ksy` | `test_data/ext2.raw` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB |
| `filesystem/gpt_partition_table.ksy` | `test_data/gpt.raw` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB |
| `filesystem/gpt_partition_table.ksy` | `test_data/gpt_in_mbr.raw` | 8388608 | no match | no match | yes | - |
| `filesystem/gpt_partition_table.ksy` | `test_data/gpt_empty.raw` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB |
| `filesystem/iso9660.ksy` | `test_data/iso9660.raw` | 366592 | gave up: operations nested more than 1024 deep | gave up: operations nested more than 1024 deep | yes | - |
| `filesystem/luks.ksy` | `test_data/luks1.raw` | 10485760 | part: 592 | part: 592 | yes | over 1 MiB |
| `filesystem/lvm2.ksy` | `test_data/lvm.raw` | 10485760 | no match | no match | yes | - |
| `filesystem/mbr_partition_table.ksy` | `tests/inputs/mbr.bin` | 5120 | part: 512 | part: 512 | yes | same |
| `filesystem/mbr_partition_table.ksy` | `test_data/mbr.raw` | 4194304 | part: 512 | part: 512 | yes | over 1 MiB |
| `filesystem/vfat.ksy` | `test_data/fat12.raw` | 4194304 | part: 62 | part: 62 | yes | over 1 MiB |
| `filesystem/vmware_vmdk.ksy` | `test_data/ext2.vmdk` | 262144 | part: 79 | part: 79 | yes | same |
| `filesystem/vmware_vmdk.ksy` | `test_data/image.vmdk` | 131072 | part: 79 | part: 79 | yes | same |
| `filesystem/zx_spectrum_tap.ksy` | `format/tap/testdata/basic_prog1.tap` | 63 | whole | whole | yes | same |
| `firmware/ines.ksy` | `format/nes/testdata/nestest.nes` | 24592 | whole | whole | yes | same |
| `firmware/ines.ksy` | `format/nes/testdata/header_ines_31.nes` | 24592 | whole | whole | yes | same |
| `firmware/ines.ksy` | `format/nes/testdata/header_nes20_4_0.nes` | 65552 | no match | no match | yes | - |
| `firmware/uf2.ksy` | `Adafruit_ESP32_Arduino_Demos/SerialESPPassthrough/Adafruit-Feather-RP2040-Passthru.uf2` | 39936 | not run: description refused: expr/bytes: first, expr/bytes: last, expr/element of an array | not run: description refused: expr/bytes: first, expr/bytes: last, expr/element of an array | - | - |
| `firmware/uf2.ksy` | `Adafruit_ESP32_Arduino_Demos/SerialESPPassthrough/Pico-RP2040-Passthru.UF2` | 68608 | not run: description refused: expr/bytes: first, expr/bytes: last, expr/element of an array | not run: description refused: expr/bytes: first, expr/bytes: last, expr/element of an array | - | - |
| `font/grub2_font.ksy` | `common/terminus-12.pf2` | 21895 | part: 8343 | part: 8343 | yes | same |
| `font/grub2_font.ksy` | `common/terminus-14.pf2` | 23941 | part: 8343 | part: 8343 | yes | same |
| `font/grub2_font.ksy` | `common/dejavu_sans_12.pf2` | 168761 | part: 56751 | part: 56751 | yes | same |
| `font/pcf_font.ksy` | `Tests/fonts/ter-x20b.pcf` | 281696 | no match | no match | yes | - |
| `font/pcf_font.ksy` | `Tests/fonts/10x20-ISO8859-1.pcf` | 25860 | no match | no match | yes | - |
| `font/pcf_font.ksy` | `Tests/fonts/10x20-ISO8859-1-fewer-characters.pcf` | 25860 | no match | no match | yes | - |
| `font/ttf.ksy` | `Tests/fonts/ArefRuqaa-Regular.ttf` | 113020 | part: 252 | part: 252 | yes | same |
| `font/ttf.ksy` | `Tests/fonts/BungeeColor-Regular_colr_Windows.ttf` | 75348 | part: 252 | part: 252 | yes | same |
| `font/ttf.ksy` | `Tests/fonts/AdobeVFPrototype.ttf` | 183752 | part: 348 | part: 348 | yes | same |
| `game/allegro_dat.ksy` | `examples/example.dat` | 10362 | not run: description refused: expr/array: last | not run: description refused: expr/array: last | - | - |
| `game/allegro_dat.ksy` | `examples/running.dat` | 38688 | not run: description refused: expr/array: last | not run: description refused: expr/array: last | - | - |
| `game/allegro_dat.ksy` | `demos/skater/level.dat` | 45148 | not run: description refused: expr/array: last | not run: description refused: expr/array: last | - | - |
| `game/doom_wad.ksy` | `levels/dm01.wad` | 67478 | part: 12 | part: 12 | yes | same |
| `game/doom_wad.ksy` | `levels/dm02.wad` | 45227 | part: 12 | part: 12 | yes | same |
| `game/doom_wad.ksy` | `levels/dm07.wad` | 41546 | part: 12 | part: 12 | yes | same |
| `game/minecraft_nbt.ksy` | `sample/bigtest.nbt` | 1544 | whole | whole | yes | same |
| `game/minecraft_nbt.ksy` | `sample/emptyComp.nbt` | 3 | no match | no match | yes | - |
| `game/minecraft_nbt.ksy` | `sample/block_states.lev.nbt` | 981311 | no match | no match | yes | - |
| `game/quake2_md2.ksy` | `test/models/MD2/faerie.md2` | 320996 | part: 68 | part: 68 | yes | same |
| `game/quake2_md2.ksy` | `test/models-nonbsd/MD2/dolphin.md2` | 95268 | part: 68 | part: 68 | yes | same |
| `game/quake2_md2.ksy` | `test/models-nonbsd/MD2/flag.md2` | 17768 | part: 68 | part: 68 | yes | same |
| `game/quake_mdl.ksy` | `test/models-nonbsd/MDL/IDPO (Quake1)/gijoe.mdl` | 766132 | whole | whole | yes | same |
| `game/quake_mdl.ksy` | `test/models-nonbsd/MDL/IDPO (Quake1)/steg.mdl` | 15561 | part: 8268 | part: 8268 | yes | same |
| `game/quake_mdl.ksy` | `test/models-nonbsd/MDL/IDPO (Quake1)/tekmechbot.MDL` | 493407 | part: 121688 | part: 121688 | yes | same |
| `geospatial/shapefile_index.ksy` | `tests/shapefiles/blockgroups.shx` | 5404 | whole | whole | yes | same |
| `geospatial/shapefile_index.ksy` | `autotest/cpp/data/poly.shx` | 180 | whole | whole | yes | same |
| `geospatial/shapefile_index.ksy` | `autotest/gnm/data/pipes.shx` | 364 | whole | whole | yes | same |
| `geospatial/shapefile_main.ksy` | `tests/shapefiles/blockgroups.shp` | 208572 | whole | whole | yes | same |
| `geospatial/shapefile_main.ksy` | `autotest/cpp/data/poly.shp` | 4580 | whole | whole | yes | same |
| `geospatial/shapefile_main.ksy` | `autotest/gnm/data/pipes.shp` | 3004 | whole | whole | yes | same |
| `hardware/dtb.ksy` | `hardware/dtb/xenvm-4.2.dtb` | 1220 | part: 40 | part: 40 | yes | same |
| `hardware/edid.ksy` | `hardware/edid/edid-1.0.bin` | 128 | part: 54 | part: 54 | yes | same |
| `hardware/edid.ksy` | `hardware/edid/edid-1.2.bin` | 128 | part: 54 | part: 54 | yes | same |
| `hardware/edid.ksy` | `hardware/edid/vesa-edid-1.4-example1.bin` | 128 | part: 54 | part: 54 | yes | same |
| `image/bmp.ksy` | `bmp.bmp` | 30 | whole | whole | yes | same |
| `image/bmp.ksy` | `ext/standard/tests/image/200x100.bmp` | 60054 | whole | whole | yes | same |
| `image/bmp.ksy` | `fixture/fixture.bmp` | 79856 | whole | whole | yes | same |
| `image/dicom.ksy` | `dicom.dcm` | 254 | no match | no match | yes | - |
| `image/dicom.ksy` | `src/pydicom/data/test_files/rtplan.dcm` | 2672 | whole | whole | yes | same |
| `image/exif.ksy` | `format/tiff/testdata/4x4.tiff` | 264 | part: 8 | part: 8 | yes | same |
| `image/exif.ksy` | `format/tiff/testdata/sub_ifd_valid.tiff` | 32 | part: 8 | part: 8 | yes | same |
| `image/exif.ksy` | `Lib/test/test_email/data/python.tiff` | 1326 | part: 8 | part: 8 | yes | same |
| `image/gif.ksy` | `gif.gif` | 14 | whole | whole | yes | same |
| `image/gif.ksy` | `gif-transparent.gif` | 42 | whole | whole | yes | same |
| `image/gif.ksy` | `format/gif/testdata/local_color_table.gif` | 48 | whole | whole | yes | same |
| `image/gimp_brush.ksy` | `image/gimp_brush/pixel.gbr` | 48 | part: 47 | part: 47 | yes | same |
| `image/gimp_brush.ksy` | `image/gimp_brush/rgba.gbr` | 92 | part: 44 | part: 44 | yes | same |
| `image/gimp_brush.ksy` | `Tests/images/gbr.gbr` | 16423 | part: 39 | part: 39 | yes | same |
| `image/icc_4.ksy` | `icc.icc` | 132 | whole | whole | yes | same |
| `image/icc_4.ksy` | `format/icc/testdata/sRGB2014.icc` | 3024 | no match | no match | yes | - |
| `image/icc_4.ksy` | `Tests/icc/sRGB_v4_ICC_preference.icc` | 60960 | part: 240 | part: 240 | yes | same |
| `image/ico.ksy` | `ico.ico` | 70 | part: 22 | part: 22 | yes | same |
| `image/ico.ksy` | `testdata/akavel.ico` | 3638 | part: 38 | part: 38 | yes | same |
| `image/ico.ksy` | `Tests/images/hopper.ico` | 1406 | part: 22 | part: 22 | yes | same |
| `image/jpeg.ksy` | `jpeg.jpg` | 107 | whole | whole | yes | same |
| `image/jpeg.ksy` | `format/jpeg/testdata/4x4.jpg` | 160 | whole | whole | yes | same |
| `image/jpeg.ksy` | `src/image/testdata/video-001.progressive.jpeg` | 20732 | whole | whole | yes | same |
| `image/nitf.ksy` | `autotest/gdrivers/data/nitf/rgb.ntf` | 8432 | not run: description refused: expr/element of an array, expr/method: substring, expr/string: to_i | not run: description refused: expr/element of an array, expr/method: substring, expr/string: to_i | - | - |
| `image/nitf.ksy` | `autotest/gdrivers/data/nitf/fake_nsif.ntf` | 1943 | not run: description refused: expr/element of an array, expr/method: substring, expr/string: to_i | not run: description refused: expr/element of an array, expr/method: substring, expr/string: to_i | - | - |
| `image/pcx.ksy` | `Tests/images/odd_stride.pcx` | 14313 | part: 128 | part: 128 | yes | same |
| `image/pcx.ksy` | `Tests/images/p_4_planes.pcx` | 136 | part: 128 | part: 128 | yes | same |
| `image/pcx.ksy` | `Tests/images/01r_00.pcx` | 836 | no match | no match | yes | - |
| `image/pcx_dcx.ksy` | `Tests/images/hopper.dcx` | 55024 | part: 12 | part: 12 | yes | same |
| `image/pif.ksy` | `test_images/colorful/colorful_BW_rle.pif` | 48 | not run: description refused: bits/in a choice of types | not run: description refused: bits/in a choice of types | - | - |
| `image/pif.ksy` | `test_images/colorful/colorful_RGB16C.pif` | 156 | not run: description refused: bits/in a choice of types | not run: description refused: bits/in a choice of types | - | - |
| `image/pif.ksy` | `test_images/colorful/colorful_RGB332_rle.pif` | 60 | not run: description refused: bits/in a choice of types | not run: description refused: bits/in a choice of types | - | - |
| `image/png.ksy` | `png-transparent.png` | 67 | not run: description refused: expr/element of an array, expr/method: substring, expr/method: to_s, expr/string: length, process/zlib | not run: description refused: expr/element of an array, expr/method: substring, expr/method: to_s, expr/string: length, process/zlib | - | - |
| `image/png.ksy` | `image/png/atch-zlib.png` | 243 | not run: description refused: expr/element of an array, expr/method: substring, expr/method: to_s, expr/string: length, process/zlib | not run: description refused: expr/element of an array, expr/method: substring, expr/method: to_s, expr/string: length, process/zlib | - | - |
| `image/png.ksy` | `image/png/gimp-v2.10-exif-iptc-xmp-icc-thumb.png` | 9170 | not run: description refused: expr/element of an array, expr/method: substring, expr/method: to_s, expr/string: length, process/zlib | not run: description refused: expr/element of an array, expr/method: substring, expr/method: to_s, expr/string: length, process/zlib | - | - |
| `image/psx_tim.ksy` | `examples/graphics/balls/ball16c.tim` | 192 | whole | whole | yes | same |
| `image/psx_tim.ksy` | `examples/graphics/gte/texture.tim` | 16928 | part: 800 | part: 800 | yes | same |
| `image/psx_tim.ksy` | `libpsn00b/psxgpu/dbugfont.tim` | 2112 | part: 80 | part: 80 | yes | same |
| `image/tga.ksy` | `targa.tga` | 47 | no match | no match | yes | - |
| `image/tga.ksy` | `Tests/images/la.tga` | 7205 | part: 18 | part: 18 | yes | same |
| `image/tga.ksy` | `autotest/gdrivers/data/tga/ref_test_suite/cbw8.tga` | 8759 | part: 44 | part: 44 | yes | same |
| `image/webp.ksy` | `webp.webp` | 26 | whole | whole | yes | same |
| `image/webp.ksy` | `format/riff/testdata/4x4.webp` | 44 | whole | whole | yes | same |
| `image/webp.ksy` | `format/riff/testdata/4x4.lossless.webp` | 34 | whole | whole | yes | same |
| `image/wmf.ksy` | `WindowsMetafile.wmf` | 224 | whole | whole | yes | same |
| `image/wmf.ksy` | `Tests/images/drawing.wmf` | 610 | whole | whole | yes | same |
| `image/wmf.ksy` | `PerlMagick/t/wmf/wizard.wmf` | 14578 | whole | whole | yes | same |
| `image/xwd.ksy` | `PerlMagick/t/x11/input.xwd` | 9862 | part: 110 | part: 110 | yes | same |
| `log/glibc_utmp.ksy` | `test_data/utmp/utmp` | 5376 | whole | whole | yes | same |
| `log/glibc_utmp.ksy` | `test_data/utmp/wtmp.1` | 1537 | no match | no match | yes | - |
| `log/systemd_journal.ksy` | `test_data/systemd.journal` | 8388608 | part: 3836520 | part: 3836520 | yes | over 1 MiB |
| `log/windows_evt_log.ksy` | `test_data/SysEvent.Evt` | 2031616 | no match | no match | yes | - |
| `machine_code/code_6502.ksy` | `bin_files/6502_functional_test.bin` | 65536 | whole | whole | yes | same |
| `macos/ds_store.ksy` | `samples/.DS_Store.ctf` | 6148 | part: 36 | part: 36 | yes | same |
| `macos/resource_fork.ksy` | `tests/data/testfile.rsrc` | 558 | part: 256 | part: 256 | yes | same |
| `macos/resource_fork.ksy` | `tests/data/empty.rsrc` | 286 | part: 256 | part: 256 | yes | same |
| `macos/resource_fork.ksy` | `tests/data/unicode.textClipping.rsrc` | 602 | part: 256 | part: 256 | yes | same |
| `media/au.ksy` | `Lib/test/test_email/data/sndhdr.au` | 28144 | part: 34 | part: 34 | yes | same |
| `media/avi.ksy` | `AudioVideoInterleave.avi` | 5686 | whole | whole | yes | same |
| `media/avi.ksy` | `format/riff/testdata/pcm.avi` | 14602 | whole | whole | yes | same |
| `media/avi.ksy` | `format/riff/testdata/mp3.avi` | 6376 | no match | no match | yes | - |
| `media/blender_blend.ksy` | `test/models/BLEND/BlenderDefault_248.blend` | 125148 | whole | whole | yes | same |
| `media/blender_blend.ksy` | `test/models/BLEND/BlenderDefault_250.blend` | 396964 | whole | whole | yes | same |
| `media/blender_blend.ksy` | `test/models/BLEND/BlenderDefault_250_Compressed.blend` | 63805 | no match | no match | yes | - |
| `media/creative_voice_file.ksy` | `fixture/fixture.voc` | 26 | whole | whole | yes | same |
| `media/id3v1_1.ksy` | `format/id3/testdata/id3v1.mp3` | 788 | part: 0 | part: 0 | yes | same |
| `media/id3v2_3.ksy` | `fixture/fixture.mp3` | 8320 | part: 86 | part: 86 | yes | same |
| `media/id3v2_3.ksy` | `format/id3/testdata/id3v23` | 45 | part: 35 | part: 35 | yes | same |
| `media/id3v2_3.ksy` | `format/id3/testdata/ctoc` | 159 | whole | whole | yes | same |
| `media/id3v2_4.ksy` | `ext/fileinfo/tests/resources/test.mp3` | 25801 | not run: description refused: expr/field that is not read yet | not run: description refused: expr/field that is not read yet | - | - |
| `media/id3v2_4.ksy` | `format/mp3/testdata/header-zeros-frames.mp3` | 256 | not run: description refused: expr/field that is not read yet | not run: description refused: expr/field that is not read yet | - | - |
| `media/id3v2_4.ksy` | `format/mp3/testdata/headerfooter.mp3` | 606 | not run: description refused: expr/field that is not read yet | not run: description refused: expr/field that is not read yet | - | - |
| `media/magicavoxel_vox.ksy` | `media/magicavoxel_vox/ball.vox` | 29298 | whole | whole | yes | same |
| `media/ogg.ksy` | `format/ogg/testdata/vorbis.ogg` | 3655 | not run: description refused: expr/element of an array | not run: description refused: expr/element of an array | - | - |
| `media/ogg.ksy` | `format/ogg/testdata/opus.ogg` | 945 | not run: description refused: expr/element of an array | not run: description refused: expr/element of an array | - | - |
| `media/ogg.ksy` | `format/ogg/testdata/flac.ogg` | 796 | not run: description refused: expr/element of an array | not run: description refused: expr/element of an array | - | - |
| `media/quicktime_mov.ksy` | `Mpeg4.mp4` | 262 | whole | whole | yes | same |
| `media/quicktime_mov.ksy` | `format/prores/testdata/prores_frame.mov` | 28415 | whole | whole | yes | same |
| `media/quicktime_mov.ksy` | `format/isobmff/testdata/avc.mp4` | 4320 | whole | whole | yes | same |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/note-on.mid` | 29 | not run: description refused: expr/cast | not run: description refused: expr/cast | - | - |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/sysex-message.mid` | 30 | not run: description refused: expr/cast | not run: description refused: expr/cast | - | - |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/tempo.mid` | 29 | not run: description refused: expr/cast | not run: description refused: expr/cast | - | - |
| `media/tracker_modules/fasttracker_xm_module.ksy` | `test-dev/data/format_xm_pattrunc.xm` | 768 | not run: description refused: expr/element of an array, expr/member of a parameter | not run: description refused: expr/element of an array, expr/member of a parameter | - | - |
| `media/tracker_modules/fasttracker_xm_module.ksy` | `test-dev/data/ft2_delay_defaults.xm` | 2614 | not run: description refused: expr/element of an array, expr/member of a parameter | not run: description refused: expr/element of an array, expr/member of a parameter | - | - |
| `media/tracker_modules/fasttracker_xm_module.ksy` | `test-dev/data/bidi_sync.xm` | 1690 | not run: description refused: expr/element of an array, expr/member of a parameter | not run: description refused: expr/element of an array, expr/member of a parameter | - | - |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/m/inside_out.s3m` | 157584 | no match | no match | yes | - |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/m/mm2flash.s3m` | 57072 | no match | no match | yes | - |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/format_s3m_schism.s3m` | 320 | part: 134 | part: 134 | yes | same |
| `media/vp8_duck_ivf.ksy` | `vp80-00-comprehensive-001.ivf` | 15850 | whole | whole | yes | same |
| `media/vp8_duck_ivf.ksy` | `vp80-00-comprehensive-002.ivf` | 18055 | whole | whole | yes | same |
| `media/vp8_duck_ivf.ksy` | `vp80-00-comprehensive-003.ivf` | 17569 | whole | whole | yes | same |
| `media/stl.ksy` | `test/models/STL/Spider_binary.stl` | 68484 | whole | whole | yes | same |
| `media/stl.ksy` | `format/stl/testdata/file.stl` | 284 | whole | whole | yes | same |
| `media/stl.ksy` | `test/models/STL/3DSMaxExport.STL` | 100084 | whole | whole | yes | same |
| `media/wav.ksy` | `wav.wav` | 44 | whole | whole | yes | same |
| `media/wav.ksy` | `Lib/test/audiodata/pluck-pcm16.wav` | 13370 | whole | whole | yes | same |
| `ml/gguf.ksy` | `models/ggml-vocab-bert-bge.gguf` | 627549 | not run: description refused: expr/array: last, expr/array: size, expr/cast, expr/element of an array, valid/on a structure | not run: description refused: expr/array: last, expr/array: size, expr/cast, expr/element of an array, valid/on a structure | - | - |
| `ml/gguf.ksy` | `models/ggml-vocab-gpt-2.gguf` | 1766807 | not run: description refused: expr/array: last, expr/array: size, expr/cast, expr/element of an array, valid/on a structure | not run: description refused: expr/array: last, expr/array: size, expr/cast, expr/element of an array, valid/on a structure | - | - |
| `network/bitcoin_transaction.ksy` | `format/bitcoin/testdata/tx_b941ddad.dat` | 359 | part: 234 | part: 234 | yes | same |
| `network/dns_packet.ksy` | `format/dns/testdata/cern-rsp` | 80 | whole | whole | yes | same |
| `network/dns_packet.ksy` | `format/dns/testdata/chained-ptr` | 65 | whole | whole | yes | same |
| `network/ethernet_frame.ksy` | `format/inet/testdata/ether8023_frame` | 178 | whole | whole | yes | same |
| `network/ipv4_packet.ksy` | `format/inet/testdata/ipv4_packet` | 996 | whole | whole | yes | same |
| `network/ipv6_packet.ksy` | `format/inet/testdata/ipv6_packet_ah_len` | 58 | whole | whole | yes | same |
| `network/ipv6_packet.ksy` | `format/inet/testdata/ipv6_packet_ext_len` | 60 | whole | whole | yes | same |
| `network/ipv6_packet.ksy` | `format/inet/testdata/ipv6_packet_hop_pad1` | 48 | whole | whole | yes | same |
| `network/microsoft_network_monitor_v2.ksy` | `test/captures/netmon_coverage.cap` | 3965 | part: 72 | part: 72 | yes | same |
| `network/rtp_packet.ksy` | `network/rtp_packet/pcma-marker.bin` | 252 | whole | whole | yes | same |
| `network/tcp_segment.ksy` | `format/inet/testdata/tcp_segment` | 44 | whole | whole | yes | same |
| `network/tcp_segment.ksy` | `format/inet/testdata/tcp_segment_sack` | 44 | whole | whole | yes | same |
| `network/udp_datagram.ksy` | `format/inet/testdata/udp_datagram` | 144 | whole | whole | yes | same |
| `network/pcap.ksy` | `tests/02-sunrise-sunset-esp.pcap` | 1352 | whole | whole | yes | same |
| `network/pcap.ksy` | `tests/3560_CDP.pcap` | 1272 | whole | whole | yes | same |
| `network/pcap.ksy` | `format/pcap/testdata/ipv4frags.pcap` | 2990 | whole | whole | yes | same |
| `security/efivar_signature_list.ksy` | `tests/machine0/data/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f` | 4801 | whole | whole | yes | same |
| `security/efivar_signature_list.ksy` | `tests/machine1/data/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f` | 4153 | whole | whole | yes | same |
| `security/efivar_signature_list.ksy` | `tests/machine0/data/dbx-d719b2cb-3d3a-4596-a3bc-dad00e67656f` | 3756 | whole | whole | yes | same |
| `security/openpgp_message.ksy` | `tests/data/keys/rpm.org-rsa-2048-test.pgp` | 1183 | not run: description refused: bits/under a condition | not run: description refused: bits/under a condition | - | - |
| `serialization/asn1/asn1_der.ksy` | `src/crypto/x509/testdata/nist-pkits/certs/GoodCACert.crt` | 896 | whole | whole | yes | same |
| `serialization/asn1/asn1_der.ksy` | `src/crypto/x509/testdata/nist-pkits/certs/ValidGeneralizedTimenotAfterDateTest8EE.crt` | 925 | whole | whole | yes | same |
| `serialization/asn1/asn1_der.ksy` | `format/asn1/testdata/openssl.rsa.key.der` | 609 | whole | whole | yes | same |
| `serialization/bson.ksy` | `format/bson/testdata/test.bson` | 321 | whole | whole | yes | same |
| `serialization/chrome_pak.ksy` | `serialization/chrome_pak/v4.pak` | 63 | part: 39 | part: 39 | yes | same |
| `serialization/chrome_pak.ksy` | `serialization/chrome_pak/v5-utf16.pak` | 50 | part: 30 | part: 30 | yes | same |
| `serialization/chrome_pak.ksy` | `serialization/chrome_pak/v5.pak` | 64 | part: 40 | part: 40 | yes | same |
| `serialization/google_protobuf.ksy` | `format/protobuf/testdata/golden_message` | 531 | not run: description refused: expr/array: last, expr/cast, expr/element of an array | not run: description refused: expr/array: last, expr/cast, expr/element of an array | - | - |
| `serialization/google_protobuf.ksy` | `format/protobuf/testdata/signed_and_nested` | 18 | not run: description refused: expr/array: last, expr/cast, expr/element of an array | not run: description refused: expr/array: last, expr/cast, expr/element of an array | - | - |
| `serialization/microsoft_cfb.ksy` | `tests/images/test-ole-file.doc` | 22016 | part: 512 | part: 512 | yes | same |
| `serialization/microsoft_cfb.ksy` | `test_data/Document.doc` | 59392 | part: 512 | part: 512 | yes | same |
| `serialization/msgpack.ksy` | `format/msgpack/testdata/types.msgpack` | 67 | whole | whole | yes | same |
| `serialization/msgpack.ksy` | `format/msgpack/testdata/arrays.msgpack` | 103 | whole | whole | yes | same |
| `serialization/msgpack.ksy` | `format/msgpack/testdata/objects.msgpack` | 208 | whole | whole | yes | same |
| `serialization/python_pickle.ksy` | `Tests/images/gif_header_data.pkl` | 1543 | whole | whole | yes | same |
| `text/base64` | `src/archive/zip/testdata/go-no-datadesc-sig.zip.base64` | 441 | not run: description missing | not run: description missing | - | - |
| `text/base64` | `src/compress/bzip2/testdata/fail-issue5747.bz2.base64` | 9771 | not run: description missing | not run: description missing | - | - |
| `text/base64` | `src/cmd/internal/buildid/testdata/a.elf.base64` | 17025 | not run: description missing | not run: description missing | - | - |
| `text/base64` | `src/debug/macho/testdata/clang-386-darwin.obj.base64` | 621 | not run: description missing | not run: description missing | - | - |
| `text/base64` | `test_data/syslog.base64` | 1686 | not run: description missing | not run: description missing | - | - |
| `text/c` | `c.c` | 10 | not run: description missing | not run: description missing | - | - |
| `text/c` | `Python/getversion.c` | 720 | not run: description missing | not run: description missing | - | - |
| `text/c` | `src/libImaging/Negative.c` | 1140 | not run: description missing | not run: description missing | - | - |
| `text/c` | `src/decoder_sinewave.c` | 5608 | not run: description missing | not run: description missing | - | - |
| `text/csv` | `autotest/ogr/data/csv/testnull.csv` | 77 | not run: description missing | not run: description missing | - | - |
| `text/csv` | `autotest/ogr/data/csv/only_strings.csv` | 43 | not run: description missing | not run: description missing | - | - |
| `text/csv` | `autotest/ogr/data/csv/header_with_line_break.csv` | 154 | not run: description missing | not run: description missing | - | - |
| `text/csv` | `autotest/ogr/data/csv/double_quotes_in_middle_of_field.csv` | 46 | not run: description missing | not run: description missing | - | - |
| `text/csv` | `autotest/ogr/data/csv/csv_with_utf8_bom.csv` | 141 | not run: description missing | not run: description missing | - | - |
| `text/json` | `json.json` | 1 | not run: description missing | not run: description missing | - | - |
| `text/json` | `autotest/ogr/data/geojson/featurecollection_point.json` | 127 | not run: description missing | not run: description missing | - | - |
| `text/json` | `autotest/ogr/data/geojson/stac_item.json` | 3121 | not run: description missing | not run: description missing | - | - |
| `text/json` | `src/cmd/internal/test2json/testdata/ascii.json` | 899 | not run: description missing | not run: description missing | - | - |
| `text/json` | `tests/conformance/data/NoData/NoData-pad.json` | 382 | not run: description missing | not run: description missing | - | - |
| `text/plain` | `README.privsep` | 8181 | not run: description missing | not run: description missing | - | - |
| `text/plain` | `images/README` | 1086 | not run: description missing | not run: description missing | - | - |
| `text/plain` | `Lib/test/cjkencodings/gb18030-utf8.txt` | 1127 | not run: description missing | not run: description missing | - | - |
| `text/plain` | `README.dns` | 1615 | not run: description missing | not run: description missing | - | - |
| `text/yaml` | `.github/workflows/ci.yml` | 1736 | not run: description missing | not run: description missing | - | - |
| `text/yaml` | `.github/release-drafter.yml` | 835 | not run: description missing | not run: description missing | - | - |
| `text/yaml` | `dfvfs/lib/cpio.yaml` | 4230 | not run: description missing | not run: description missing | - | - |
| `windows/regf.ksy` | `images/minimal` | 8192 | whole | whole | yes | same |
| `windows/regf.ksy` | `images/rlenvalue_test_hive` | 12288 | whole | whole | yes | same |
| `windows/regf.ksy` | `images/special` | 8192 | whole | whole | yes | same |
| `windows/windows_lnk_file.ksy` | `test_data/example.lnk` | 1244 | part: 316 | part: 316 | yes | same |
| `windows/windows_lnk_file.ksy` | `test_data/NeroInfoTool.lnk` | 2716 | part: 1635 | part: 1635 | yes | same |
| `windows/windows_lnk_file.ksy` | `test_data/unpaired_surrogate.lnk` | 1103 | part: 555 | part: 555 | yes | same |
| `windows/windows_minidump.ksy` | `testdata/invalid-parameter.dmp` | 44629 | part: 32 | part: 32 | yes | same |
| `windows/windows_minidump.ksy` | `testdata/linux-mini.dmp` | 27549 | part: 32 | part: 32 | yes | same |
| `windows/windows_minidump.ksy` | `testdata/simple-crashpad.dmp` | 18512 | part: 32 | part: 32 | yes | same |
| `windows/windows_resource_file.ksy` | `llvm/test/tools/llvm-cvtres/Inputs/name.res` | 92 | whole | whole | yes | same |
| `windows/windows_resource_file.ksy` | `llvm/test/tools/llvm-cvtres/Inputs/languages.res` | 452 | whole | whole | yes | same |
| `windows/windows_resource_file.ksy` | `llvm/test/tools/llvm-cvtres/Inputs/test_resource.res` | 2332 | whole | whole | yes | same |

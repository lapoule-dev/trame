# The corpus read by both engines

- Manifest: `manifest.tsv`
- Revision: `8654656f8d7e1248714618d9c174d7a2d7f4d1c9`
- Types with no description, read with a structure of the model: `text/json` (`json`), `text/plain` (`lines`), `text/yaml` (`yaml`)
- Files named: 303
- Types: 125

Each file is checked by both engines. `whole`: the description reads every
byte. `part: N`: it reads N bytes, fewer than the file holds. `no match`: the
file is not what the description says. `gave up`: the engine stopped before
it could tell. `not run`: says why.

A type that has no description is read with the structure that the model
holds for it, when it is text that the model knows: the list above names
those types, when there are some. What is said of a description is then
said of that structure.

"Agree" says whether the two answers are the same. "Data" compares the
JSON the two engines write, for a file that matches and is at most 1 MiB:
`same`, `differs`, `none` with the reason when neither writes it, `-` when
there is nothing to compare.

In the table of types, a file on which the engines disagree counts under
"Disagree" only, and one they did not both read under "Not read".
"Unread" is the number of instances the parser of the type leaves out, `-`
when there is no parser.

An instance read at a position that cannot be read in a file, and that
nothing the file needs asks for, is left out of its data: the file matches
all the same. "Instances left out" lists the files where that happened,
with how many instances; a file that matches and is not there has none.
Checking and writing the data must leave out the same instances, with both
engines: `differs` when they do not, which counts as a disagreement. `not
told`: the engines gave up on the plan that says what was left out, and
checked the file with the one that does not, which is less deep. These are
not the instances of "Unread", which the parser reads in no file.

"Given" is how many bytes of a file are given to a field: those covered
by at least one field that holds no other, each counted once, wherever it
was read. Bytes that are decoded before they are read are given when every
byte they decode to is, and not at all otherwise. It is counted for a file
that matches and is at most 1 MiB, `-` otherwise. A file is explained whole
when every byte is given to a field, whatever `check` says of the end
reached. "Bytes given" is the sum over those files, of the sum of their
sizes.

## Totals

| | Reference | Compiled |
|---|---:|---:|
| Read whole | 126 | 126 |
| Read in part | 114 | 114 |
| Does not match | 26 | 26 |
| Gave up | 2 | 2 |
| Not run: file missing or differing | 0 | 0 |
| Not run: description missing or unreadable | 14 | 14 |
| Not run: description refused | 21 | 21 |
| Not run: not compiled | 0 | 0 |

- Engines agree: 268 of 268 files both ran on
- Read whole by both: 126 with no instance left out, 0 with instances left out
- Read in part by both: 97 with no instance left out, 16 with instances left out
- Instances left out: 624 in 16 files; not told in 1 files; the runs differ in 0 files
- Data: 229 same, 0 differ, 0 not written, 11 over 1 MiB
- Explained whole: 132 of 229 files that match and are at most 1 MiB
- Bytes given to a field, in those files: 4108094 of 7220849

## Types

| Type | Files | Whole | In part | No match | Not read | Disagree | Unread | Explained | Bytes given |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `3d/gltf_binary.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 2 | 6620 of 6620 |
| `archive/android_bootldr_huawei.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 1 | 1584 of 1584 |
| `archive/android_sparse.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 1 | 1152 of 1172 |
| `archive/cpio_old_le.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 2048 of 2048 |
| `archive/gzip.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 1 | 93 of 96 |
| `archive/lzh.ksy` | 3 | 1 | 0 | 2 | 0 | 0 | 0 | 0 | 6853 of 6865 |
| `archive/mozilla_mar.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 | 0 | 2247 of 2257 |
| `archive/nix_nar.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - | - | - |
| `archive/rar.ksy` | 3 | 1 | 0 | 2 | 0 | 0 | 0 | 1 | 53 of 53 |
| `archive/rpm.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - | - | - |
| `archive/xar.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 | 1 | 1080 of 1132 |
| `archive/zchunk.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - | - | - |
| `archive/zip.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 | 2 | 434 of 434 |
| `common/riff.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 1 | 3 | 5756 of 5756 |
| `common/utf16_with_bom.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 402 of 402 |
| `common/utf8_string.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 2193 of 2193 |
| `database/dbf.ksy` | 3 | 2 | 1 | 0 | 0 | 0 | 0 | 2 | 1827 of 1828 |
| `database/gettext_mo.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 1 | 942 of 964 |
| `database/sqlite3.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 | 0 | 342 of 1034240 |
| `executable/android_nanoapp_header.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 40 of 40 |
| `executable/dex.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 | 0 | 1838 of 2376 |
| `executable/dos_mz.ksy` | 2 | 0 | 1 | 1 | 0 | 0 | 0 | 0 | 128 of 1462 |
| `executable/elf.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 6 | 1 | 10316 of 10624 |
| `executable/java_class.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 400 of 400 |
| `executable/mach_o.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 1 | 1 | 2948 of 54298 |
| `executable/mach_o_fat.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 | 0 | 156222 of 537387 |
| `executable/microsoft_pe.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 274667 of 276423 |
| `executable/python_pyc_27.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 | 1 | 398 of 688 |
| `executable/swf.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 820 of 820 |
| `filesystem/amlogic_emmc_partitions.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 690 of 1304 |
| `filesystem/apm_partition_table.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | - | - |
| `filesystem/cramfs.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 1 | 4096 of 4096 |
| `filesystem/ext2.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | - | - |
| `filesystem/gpt_partition_table.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | - | - |
| `filesystem/iso9660.ksy` | 1 | 0 | 0 | 0 | 1 | 0 | 0 | - | - |
| `filesystem/luks.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | - | - |
| `filesystem/lvm2.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | - | - |
| `filesystem/mbr_partition_table.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 | 0 | 512 of 5120 |
| `filesystem/vfat.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | - | - |
| `filesystem/vmware_vmdk.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 | 0 | 156830 of 393216 |
| `filesystem/zx_spectrum_tap.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 63 of 63 |
| `firmware/ines.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 | 2 | 49184 of 49184 |
| `firmware/uf2.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - | - | - |
| `font/grub2_font.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 214585 of 214597 |
| `font/pcf_font.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 18836 of 333416 |
| `font/ttf.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 1 | 0 | 852 of 372120 |
| `game/allegro_dat.ksy` | 3 | 0 | 0 | 3 | 0 | 0 | 0 | - | - |
| `game/doom_wad.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 3 | 154251 of 154251 |
| `game/minecraft_nbt.ksy` | 3 | 1 | 0 | 1 | 1 | 0 | 0 | 1 | 1544 of 1544 |
| `game/quake2_md2.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 3 | 434032 of 434032 |
| `game/quake_mdl.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 | 1 | 896088 of 1275100 |
| `geospatial/shapefile_index.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 5948 of 5948 |
| `geospatial/shapefile_main.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 216156 of 216156 |
| `hardware/dtb.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 1193 of 1220 |
| `hardware/edid.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 162 of 384 |
| `image/bmp.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 139940 of 139940 |
| `image/dicom.ksy` | 2 | 1 | 0 | 1 | 0 | 0 | 0 | 1 | 2672 of 2672 |
| `image/exif.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 1 | 552 of 1622 |
| `image/gif.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 104 of 104 |
| `image/gimp_brush.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 3 | 16563 of 16563 |
| `image/icc_4.ksy` | 3 | 1 | 1 | 1 | 0 | 0 | 1 | 1 | 372 of 61092 |
| `image/ico.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 3 | 5114 of 5114 |
| `image/jpeg.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 20999 of 20999 |
| `image/nitf.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - | - | - |
| `image/pcx.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 991 of 15285 |
| `image/pcx_dcx.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 86 of 55024 |
| `image/pif.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 3 | 264 of 264 |
| `image/png.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - | - | - |
| `image/psx_tim.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 | 1 | 1072 of 19232 |
| `image/tga.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 1130 of 16011 |
| `image/webp.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 104 of 104 |
| `image/wmf.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 1 | 15398 of 15412 |
| `image/xwd.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 109 of 9862 |
| `log/glibc_utmp.ksy` | 2 | 1 | 0 | 1 | 0 | 0 | 0 | 1 | 5376 of 5376 |
| `log/systemd_journal.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | - | - |
| `log/windows_evt_log.ksy` | 1 | 0 | 0 | 1 | 0 | 0 | 0 | - | - |
| `machine_code/code_6502.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 65536 of 65536 |
| `macos/ds_store.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 1 | 0 | 1329 of 6148 |
| `macos/resource_fork.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 3 | 1446 of 1446 |
| `media/au.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 34 of 28144 |
| `media/avi.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 | 2 | 20288 of 20288 |
| `media/blender_blend.ksy` | 3 | 2 | 0 | 1 | 0 | 0 | 0 | 0 | 515918 of 522112 |
| `media/creative_voice_file.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 26 of 26 |
| `media/id3v1_1.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 128 of 788 |
| `media/id3v2_3.ksy` | 3 | 1 | 2 | 0 | 0 | 0 | 0 | 1 | 280 of 8524 |
| `media/id3v2_4.ksy` | 3 | 0 | 2 | 1 | 0 | 0 | 0 | 0 | 86 of 862 |
| `media/magicavoxel_vox.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 29298 of 29298 |
| `media/ogg.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 5396 of 5396 |
| `media/quicktime_mov.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 32997 of 32997 |
| `media/standard_midi_file.ksy` | 3 | 1 | 0 | 2 | 0 | 0 | 0 | 1 | 30 of 30 |
| `media/tracker_modules/fasttracker_xm_module.ksy` | 3 | 0 | 0 | 0 | 3 | 0 | - | - | - |
| `media/tracker_modules/s3m.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 197163 of 214976 |
| `media/vp8_duck_ivf.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 51474 of 51474 |
| `media/stl.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 168852 of 168852 |
| `media/wav.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 13414 of 13414 |
| `ml/gguf.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - | - | - |
| `network/bitcoin_transaction.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 234 of 359 |
| `network/dns_packet.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 145 of 145 |
| `network/ethernet_frame.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 178 of 178 |
| `network/ipv4_packet.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 996 of 996 |
| `network/ipv6_packet.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 166 of 166 |
| `network/microsoft_network_monitor_v2.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 0 | 0 | 3811 of 3965 |
| `network/rtp_packet.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 252 of 252 |
| `network/tcp_segment.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 88 of 88 |
| `network/udp_datagram.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 144 of 144 |
| `network/pcap.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 2 | 5183 of 5614 |
| `security/efivar_signature_list.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 12710 of 12710 |
| `security/openpgp_message.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 1183 of 1183 |
| `serialization/asn1/asn1_der.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 2430 of 2430 |
| `serialization/bson.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 294 of 321 |
| `serialization/chrome_pak.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 3 | 177 of 177 |
| `serialization/google_protobuf.ksy` | 2 | 2 | 0 | 0 | 0 | 0 | 0 | 2 | 549 of 549 |
| `serialization/microsoft_cfb.ksy` | 2 | 0 | 2 | 0 | 0 | 0 | 0 | 0 | 4992 of 81408 |
| `serialization/msgpack.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 378 of 378 |
| `serialization/python_pickle.ksy` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 1541 of 1543 |
| `text/base64` | 5 | 0 | 0 | 0 | 5 | 0 | - | - | - |
| `text/c` | 4 | 0 | 0 | 0 | 4 | 0 | - | - | - |
| `text/csv` | 5 | 0 | 0 | 0 | 5 | 0 | - | - | - |
| `text/json` | 5 | 3 | 0 | 2 | 0 | 0 | 0 | 1 | 330 of 510 |
| `text/plain` | 4 | 2 | 0 | 2 | 0 | 0 | 0 | 0 | 9576 of 9796 |
| `text/yaml` | 3 | 1 | 0 | 2 | 0 | 0 | 0 | 0 | 1158 of 1736 |
| `windows/regf.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 0 | 27382 of 28672 |
| `windows/windows_lnk_file.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 1787 of 5063 |
| `windows/windows_minidump.ksy` | 3 | 0 | 3 | 0 | 0 | 0 | 0 | 0 | 78568 of 90690 |
| `windows/windows_resource_file.ksy` | 3 | 3 | 0 | 0 | 0 | 0 | 0 | 3 | 2876 of 2876 |

## Files

| Type | File | Size | Reference | Compiled | Agree | Data | Given |
|---|---|---:|---|---|---|---|---:|
| `3d/gltf_binary.ksy` | `test/models/glTF2/BoxBadNormals-glTF-Binary/BoxBadNormals.glb` | 1924 | whole | whole | yes | same | 1924 |
| `3d/gltf_binary.ksy` | `test/models/glTF2/BoxTextured-glTF-Binary/BoxTextured.glb` | 4696 | whole | whole | yes | same | 4696 |
| `3d/gltf_binary.ksy` | `test/models/glTF2/2CylinderEngine-glTF-Binary/2CylinderEngine.glb` | 1838084 | whole | whole | yes | over 1 MiB | - |
| `archive/android_bootldr_huawei.ksy` | `archive/android_bootldr_huawei/bootloader-angler-shortened.img` | 1584 | part: 1356 | part: 1356 | yes | same | 1584 |
| `archive/android_sparse.ksy` | `archive/android_sparse/extended-headers.img` | 1128 | whole | whole | yes | same | 1108 |
| `archive/android_sparse.ksy` | `archive/android_sparse/fill-4k-zeros.img` | 44 | whole | whole | yes | same | 44 |
| `archive/cpio_old_le.ksy` | `test_data/syslog.bin.cpio` | 1536 | whole | whole | yes | same | 1536 |
| `archive/cpio_old_le.ksy` | `fixture/fixture-bin.cpio` | 512 | whole | whole | yes | same | 512 |
| `archive/gzip.ksy` | `gzip.gz` | 20 | whole | whole | yes | same | 20 |
| `archive/gzip.ksy` | `gzip-name.gz` | 22 | whole | whole | yes | same | 21 |
| `archive/gzip.ksy` | `format/gzip/testdata/flags.gz` | 54 | whole | whole | yes | same | 52 |
| `archive/lzh.ksy` | `test/archives/lha213/lh0.lzh` | 6865 | whole | whole | yes | same | 6853 |
| `archive/lzh.ksy` | `test/archives/lha213/lh5.lzh` | 7037 | no match | no match | yes | - | - |
| `archive/lzh.ksy` | `test/archives/lha255e/subdir.lzh` | 72 | no match | no match | yes | - | - |
| `archive/mozilla_mar.ksy` | `tests/test-bz2.mar` | 1201 | part: 392 | part: 392 | yes | same | 1196 |
| `archive/mozilla_mar.ksy` | `tests/test-xz.mar` | 1056 | part: 128 | part: 128 | yes | same | 1051 |
| `archive/nix_nar.ksy` | `src/libutil-tests/data/nars/regular-one-byte-zero-padding.nar` | 120 | not run: description refused: expr/bytes as a value, expr/bytes: max, expr/bytes: min, expr/bytes: size, expr/element read again inside itself | not run: description refused: expr/bytes as a value, expr/bytes: max, expr/bytes: min, expr/bytes: size, expr/element read again inside itself | - | - | - |
| `archive/nix_nar.ksy` | `src/libutil-tests/fuzz/data/nars/simple.nar` | 856 | not run: description refused: expr/bytes as a value, expr/bytes: max, expr/bytes: min, expr/bytes: size, expr/element read again inside itself | not run: description refused: expr/bytes as a value, expr/bytes: max, expr/bytes: min, expr/bytes: size, expr/element read again inside itself | - | - | - |
| `archive/nix_nar.ksy` | `src/libutil-tests/fuzz/data/nars/case.nar` | 2416 | not run: description refused: expr/bytes as a value, expr/bytes: max, expr/bytes: min, expr/bytes: size, expr/element read again inside itself | not run: description refused: expr/bytes as a value, expr/bytes: max, expr/bytes: min, expr/bytes: size, expr/element read again inside itself | - | - | - |
| `archive/rar.ksy` | `rar14.rar` | 29 | no match | no match | yes | - | - |
| `archive/rar.ksy` | `rar4.rar` | 53 | whole | whole | yes | same | 53 |
| `archive/rar.ksy` | `rar5.rar` | 65 | no match | no match | yes | - | - |
| `archive/rpm.ksy` | `archive/rpm/hardlinks-ghosts-v4.rpm` | 7829 | not run: description refused: type/more than 16 values kept | not run: description refused: type/more than 16 values kept | - | - | - |
| `archive/rpm.ksy` | `archive/rpm/hardlinks-ghosts-v6.rpm` | 7492 | not run: description refused: type/more than 16 values kept | not run: description refused: type/more than 16 values kept | - | - | - |
| `archive/rpm.ksy` | `tests/data/RPMS/hello-1.0-1.x86_64.rpm-v3` | 4374 | not run: description refused: type/more than 16 values kept | not run: description refused: type/more than 16 values kept | - | - | - |
| `archive/xar.ksy` | `archive/xar/md5-dir.xar` | 354 | part: 338 | part: 338 | yes | same | 338 |
| `archive/xar.ksy` | `archive/xar/nocksum-dir.xar` | 299 | whole | whole | yes | same | 299 |
| `archive/xar.ksy` | `archive/xar/sha1-file-nocomp.xar` | 479 | part: 443 | part: 443 | yes | same | 443 |
| `archive/zchunk.ksy` | `archive/zchunk/mini-dict.zck` | 280 | not run: description refused: expr/element of bytes, type/more than 16 values kept | not run: description refused: expr/element of bytes, type/more than 16 values kept | - | - | - |
| `archive/zchunk.ksy` | `archive/zchunk/mini-uncomp-cksums.zck` | 308 | not run: description refused: expr/element of bytes, type/more than 16 values kept | not run: description refused: expr/element of bytes, type/more than 16 values kept | - | - | - |
| `archive/zchunk.ksy` | `archive/zchunk/mini-dict.zhr` | 202 | not run: description refused: expr/element of bytes, type/more than 16 values kept | not run: description refused: expr/element of bytes, type/more than 16 values kept | - | - | - |
| `archive/zip.ksy` | `zip.zip` | 22 | whole | whole | yes | same | 22 |
| `archive/zip.ksy` | `src/archive/zip/testdata/test.zip` | 1170 | no match | no match | yes | - | - |
| `archive/zip.ksy` | `src/archive/zip/testdata/winxp.zip` | 412 | whole | whole | yes | same | 412 |
| `common/riff.ksy` | `wav.wav` | 44 | whole | whole | yes | same | 44 |
| `common/riff.ksy` | `AudioVideoInterleave.avi` | 5686 | whole | whole | yes | same | 5686 |
| `common/riff.ksy` | `webp.webp` | 26 | whole | whole | yes | same | 26 |
| `common/utf16_with_bom.ksy` | `fixture/fixture-utf16-be-bom.xml` | 200 | whole | whole | yes | same | 200 |
| `common/utf16_with_bom.ksy` | `fixture/fixture-utf16-le-bom.xml` | 202 | whole | whole | yes | same | 202 |
| `common/utf8_string.ksy` | `Lib/test/cjkencodings/big5-utf8.txt` | 564 | whole | whole | yes | same | 564 |
| `common/utf8_string.ksy` | `Lib/test/cjkencodings/euc_kr-utf8.txt` | 586 | whole | whole | yes | same | 586 |
| `common/utf8_string.ksy` | `Lib/test/cjkencodings/gbk-utf8.txt` | 1043 | whole | whole | yes | same | 1043 |
| `database/dbf.ksy` | `autotest/cpp/data/poly.dbf` | 529 | whole | whole | yes | same | 529 |
| `database/dbf.ksy` | `autotest/gdrivers/data/miramon/normal/2x3_6_categs.dbf` | 409 | whole | whole | yes | same | 409 |
| `database/dbf.ksy` | `autotest/gcore/data/gtiff/testrat.tif.vat.dbf` | 890 | part: 889 | part: 889 | yes | same | 889 |
| `database/gettext_mo.ksy` | `Lib/test/test_tools/msgfmt_data/fuzzy.mo` | 40 | part: 28 | part: 28 | yes | same | 40 |
| `database/gettext_mo.ksy` | `Lib/test/test_tools/msgfmt_data/general.mo` | 723 | part: 28 | part: 28 | yes | same | 705 |
| `database/gettext_mo.ksy` | `ext/gettext/tests/locale/en_US.UTF-8/LC_MESSAGES/messages.mo` | 201 | part: 28 | part: 28 | yes | same | 197 |
| `database/sqlite3.ksy` | `autotest/ogr/data/sqlite/first_geometry_null.db` | 24576 | part: 118 | part: 118 | yes | same | 118 |
| `database/sqlite3.ksy` | `test_data/firefox/downloads.sqlite` | 2048 | part: 110 | part: 110 | yes | same | 110 |
| `database/sqlite3.ksy` | `ChinookDatabase/DataSources/Chinook_Sqlite.sqlite` | 1007616 | part: 114 | part: 114 | yes | same | 114 |
| `executable/android_nanoapp_header.ksy` | `executable/android_nanoapp_header/imu_cal.napp_header` | 40 | whole | whole | yes | same | 40 |
| `executable/dex.ksy` | `tests/data/APK/FieldsTest.dex` | 940 | part: 112 | part: 112 | yes | same | 745 |
| `executable/dex.ksy` | `tests/data/APK/FillArrays.dex` | 884 | part: 112 | part: 112 | yes | same | 623 |
| `executable/dex.ksy` | `tests/data/APK/Test.dex` | 552 | part: 112 | part: 112 | yes | same | 470 |
| `executable/dos_mz.ksy` | `dosexecutable.exe` | 64 | no match | no match | yes | - | - |
| `executable/dos_mz.ksy` | `newexecutable.exe` | 1462 | part: 128 | part: 128 | yes | same | 128 |
| `executable/elf.ksy` | `executable/elf/small.o` | 76 | part: 52 | part: 52 | yes | same | 76 |
| `executable/elf.ksy` | `executable/elf/hello_world.out` | 996 | part: 64 | part: 64 | yes | same | 977 |
| `executable/elf.ksy` | `executable/elf/elf-NetBSD-x86_64-echo` | 9552 | part: 64 | part: 64 | yes | same | 9263 |
| `executable/java_class.ksy` | `executable/java_class/LongType.class` | 278 | whole | whole | yes | same | 278 |
| `executable/java_class.ksy` | `java-class.class` | 122 | whole | whole | yes | same | 122 |
| `executable/mach_o.ksy` | `macho` | 4096 | part: 300 | part: 300 | yes | same | 347 |
| `executable/mach_o.ksy` | `macho-ml` | 164 | whole | whole | yes | same | 164 |
| `executable/mach_o.ksy` | `format/apple/macho/testdata/darwin_aarch64/a_dynamic` | 50038 | part: 1456 | part: 1456 | yes | same | 2437 |
| `executable/mach_o_fat.ksy` | `executable/mach_o_fat/MachO-iOS-armv7-armv7s-arm64-Helloworld` | 306240 | part: 68 | part: 68 | yes | same | 147775 |
| `executable/mach_o_fat.ksy` | `format/apple/macho/testdata/darwin_fat/a_dynamic` | 115574 | part: 48 | part: 48 | yes | same | 4267 |
| `executable/mach_o_fat.ksy` | `format/apple/macho/testdata/darwin_fat/a_static` | 115573 | part: 48 | part: 48 | yes | same | 4180 |
| `executable/microsoft_pe.ksy` | `portableexecutable.exe` | 268 | part: 64 | part: 64 | yes | same | 64 |
| `executable/microsoft_pe.ksy` | `src/debug/pe/testdata/gcc-amd64-mingw-exec` | 273083 | part: 64 | part: 64 | yes | same | 272131 |
| `executable/microsoft_pe.ksy` | `test_data/test_pe.exe` | 3072 | part: 64 | part: 64 | yes | same | 2472 |
| `executable/python_pyc_27.ksy` | `test/bytecode_2.7/01_dead_code.pyc` | 275 | whole | whole | yes | same | 275 |
| `executable/python_pyc_27.ksy` | `test/bytecode_2.7/02_complex.pyc` | 144 | part: 58 | part: 58 | yes | same | 58 |
| `executable/python_pyc_27.ksy` | `test/bytecode_2.7/05_24_float.pyc` | 269 | part: 65 | part: 65 | yes | same | 65 |
| `executable/swf.ksy` | `flash.swf` | 140 | whole | whole | yes | same | 140 |
| `executable/swf.ksy` | `ext/standard/tests/image/test4pix.swf` | 609 | whole | whole | yes | same | 609 |
| `executable/swf.ksy` | `ext/standard/tests/image/200x100.swf` | 71 | whole | whole | yes | same | 71 |
| `filesystem/amlogic_emmc_partitions.ksy` | `filesystem/amlogic_emmc_partitions/amlogic-s905y2.bin` | 1304 | part: 744 | part: 744 | yes | same | 690 |
| `filesystem/apm_partition_table.ksy` | `test_data/apm.dmg` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB | - |
| `filesystem/cramfs.ksy` | `tests/inputs/cramfs.bin` | 4096 | part: 76 | part: 76 | yes | same | 4096 |
| `filesystem/ext2.ksy` | `test_data/ext2.raw` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB | - |
| `filesystem/gpt_partition_table.ksy` | `test_data/gpt.raw` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB | - |
| `filesystem/gpt_partition_table.ksy` | `test_data/gpt_in_mbr.raw` | 8388608 | part: 0 | part: 0 | yes | over 1 MiB | - |
| `filesystem/gpt_partition_table.ksy` | `test_data/gpt_empty.raw` | 4194304 | part: 0 | part: 0 | yes | over 1 MiB | - |
| `filesystem/iso9660.ksy` | `test_data/iso9660.raw` | 366592 | gave up: operations nested more than 1024 deep | gave up: operations nested more than 1024 deep | yes | - | - |
| `filesystem/luks.ksy` | `test_data/luks1.raw` | 10485760 | part: 592 | part: 592 | yes | over 1 MiB | - |
| `filesystem/lvm2.ksy` | `test_data/lvm.raw` | 10485760 | part: 4120 | part: 4120 | yes | over 1 MiB | - |
| `filesystem/mbr_partition_table.ksy` | `tests/inputs/mbr.bin` | 5120 | part: 512 | part: 512 | yes | same | 512 |
| `filesystem/mbr_partition_table.ksy` | `test_data/mbr.raw` | 4194304 | part: 512 | part: 512 | yes | over 1 MiB | - |
| `filesystem/vfat.ksy` | `test_data/fat12.raw` | 4194304 | part: 62 | part: 62 | yes | over 1 MiB | - |
| `filesystem/vmware_vmdk.ksy` | `test_data/ext2.vmdk` | 262144 | part: 79 | part: 79 | yes | same | 78415 |
| `filesystem/vmware_vmdk.ksy` | `test_data/image.vmdk` | 131072 | part: 79 | part: 79 | yes | same | 78415 |
| `filesystem/zx_spectrum_tap.ksy` | `format/tap/testdata/basic_prog1.tap` | 63 | whole | whole | yes | same | 63 |
| `firmware/ines.ksy` | `format/nes/testdata/nestest.nes` | 24592 | whole | whole | yes | same | 24592 |
| `firmware/ines.ksy` | `format/nes/testdata/header_ines_31.nes` | 24592 | whole | whole | yes | same | 24592 |
| `firmware/ines.ksy` | `format/nes/testdata/header_nes20_4_0.nes` | 65552 | no match | no match | yes | - | - |
| `firmware/uf2.ksy` | `Adafruit_ESP32_Arduino_Demos/SerialESPPassthrough/Adafruit-Feather-RP2040-Passthru.uf2` | 39936 | not run: description refused: expr/bytes: first, expr/bytes: last | not run: description refused: expr/bytes: first, expr/bytes: last | - | - | - |
| `firmware/uf2.ksy` | `Adafruit_ESP32_Arduino_Demos/SerialESPPassthrough/Pico-RP2040-Passthru.UF2` | 68608 | not run: description refused: expr/bytes: first, expr/bytes: last | not run: description refused: expr/bytes: first, expr/bytes: last | - | - | - |
| `font/grub2_font.ksy` | `common/terminus-12.pf2` | 21895 | part: 8343 | part: 8343 | yes | same | 21891 |
| `font/grub2_font.ksy` | `common/terminus-14.pf2` | 23941 | part: 8343 | part: 8343 | yes | same | 23937 |
| `font/grub2_font.ksy` | `common/dejavu_sans_12.pf2` | 168761 | part: 56751 | part: 56751 | yes | same | 168757 |
| `font/pcf_font.ksy` | `Tests/fonts/ter-x20b.pcf` | 281696 | part: 152 | part: 152 | yes | same | 13836 |
| `font/pcf_font.ksy` | `Tests/fonts/10x20-ISO8859-1.pcf` | 25860 | part: 152 | part: 152 | yes | same | 2500 |
| `font/pcf_font.ksy` | `Tests/fonts/10x20-ISO8859-1-fewer-characters.pcf` | 25860 | part: 152 | part: 152 | yes | same | 2500 |
| `font/ttf.ksy` | `Tests/fonts/ArefRuqaa-Regular.ttf` | 113020 | part: 252 | part: 252 | yes | same | 252 |
| `font/ttf.ksy` | `Tests/fonts/BungeeColor-Regular_colr_Windows.ttf` | 75348 | part: 252 | part: 252 | yes | same | 252 |
| `font/ttf.ksy` | `Tests/fonts/AdobeVFPrototype.ttf` | 183752 | part: 348 | part: 348 | yes | same | 348 |
| `game/allegro_dat.ksy` | `examples/example.dat` | 10362 | no match | no match | yes | - | - |
| `game/allegro_dat.ksy` | `examples/running.dat` | 38688 | no match | no match | yes | - | - |
| `game/allegro_dat.ksy` | `demos/skater/level.dat` | 45148 | no match | no match | yes | - | - |
| `game/doom_wad.ksy` | `levels/dm01.wad` | 67478 | part: 12 | part: 12 | yes | same | 67478 |
| `game/doom_wad.ksy` | `levels/dm02.wad` | 45227 | part: 12 | part: 12 | yes | same | 45227 |
| `game/doom_wad.ksy` | `levels/dm07.wad` | 41546 | part: 12 | part: 12 | yes | same | 41546 |
| `game/minecraft_nbt.ksy` | `sample/bigtest.nbt` | 1544 | whole | whole | yes | same | 1544 |
| `game/minecraft_nbt.ksy` | `sample/emptyComp.nbt` | 3 | no match | no match | yes | - | - |
| `game/minecraft_nbt.ksy` | `sample/block_states.lev.nbt` | 981311 | gave up: more than 15963120 steps | gave up: more than 15963120 steps | yes | - | - |
| `game/quake2_md2.ksy` | `test/models/MD2/faerie.md2` | 320996 | part: 68 | part: 68 | yes | same | 320996 |
| `game/quake2_md2.ksy` | `test/models-nonbsd/MD2/dolphin.md2` | 95268 | part: 68 | part: 68 | yes | same | 95268 |
| `game/quake2_md2.ksy` | `test/models-nonbsd/MD2/flag.md2` | 17768 | part: 68 | part: 68 | yes | same | 17768 |
| `game/quake_mdl.ksy` | `test/models-nonbsd/MDL/IDPO (Quake1)/gijoe.mdl` | 766132 | whole | whole | yes | same | 766132 |
| `game/quake_mdl.ksy` | `test/models-nonbsd/MDL/IDPO (Quake1)/steg.mdl` | 15561 | part: 8268 | part: 8268 | yes | same | 8268 |
| `game/quake_mdl.ksy` | `test/models-nonbsd/MDL/IDPO (Quake1)/tekmechbot.MDL` | 493407 | part: 121688 | part: 121688 | yes | same | 121688 |
| `geospatial/shapefile_index.ksy` | `tests/shapefiles/blockgroups.shx` | 5404 | whole | whole | yes | same | 5404 |
| `geospatial/shapefile_index.ksy` | `autotest/cpp/data/poly.shx` | 180 | whole | whole | yes | same | 180 |
| `geospatial/shapefile_index.ksy` | `autotest/gnm/data/pipes.shx` | 364 | whole | whole | yes | same | 364 |
| `geospatial/shapefile_main.ksy` | `tests/shapefiles/blockgroups.shp` | 208572 | whole | whole | yes | same | 208572 |
| `geospatial/shapefile_main.ksy` | `autotest/cpp/data/poly.shp` | 4580 | whole | whole | yes | same | 4580 |
| `geospatial/shapefile_main.ksy` | `autotest/gnm/data/pipes.shp` | 3004 | whole | whole | yes | same | 3004 |
| `hardware/dtb.ksy` | `hardware/dtb/xenvm-4.2.dtb` | 1220 | part: 40 | part: 40 | yes | same | 1193 |
| `hardware/edid.ksy` | `hardware/edid/edid-1.0.bin` | 128 | part: 54 | part: 54 | yes | same | 54 |
| `hardware/edid.ksy` | `hardware/edid/edid-1.2.bin` | 128 | part: 54 | part: 54 | yes | same | 54 |
| `hardware/edid.ksy` | `hardware/edid/vesa-edid-1.4-example1.bin` | 128 | part: 54 | part: 54 | yes | same | 54 |
| `image/bmp.ksy` | `bmp.bmp` | 30 | whole | whole | yes | same | 30 |
| `image/bmp.ksy` | `ext/standard/tests/image/200x100.bmp` | 60054 | whole | whole | yes | same | 60054 |
| `image/bmp.ksy` | `fixture/fixture.bmp` | 79856 | whole | whole | yes | same | 79856 |
| `image/dicom.ksy` | `dicom.dcm` | 254 | no match | no match | yes | - | - |
| `image/dicom.ksy` | `src/pydicom/data/test_files/rtplan.dcm` | 2672 | whole | whole | yes | same | 2672 |
| `image/exif.ksy` | `format/tiff/testdata/4x4.tiff` | 264 | part: 8 | part: 8 | yes | same | 239 |
| `image/exif.ksy` | `format/tiff/testdata/sub_ifd_valid.tiff` | 32 | part: 8 | part: 8 | yes | same | 32 |
| `image/exif.ksy` | `Lib/test/test_email/data/python.tiff` | 1326 | part: 8 | part: 8 | yes | same | 281 |
| `image/gif.ksy` | `gif.gif` | 14 | whole | whole | yes | same | 14 |
| `image/gif.ksy` | `gif-transparent.gif` | 42 | whole | whole | yes | same | 42 |
| `image/gif.ksy` | `format/gif/testdata/local_color_table.gif` | 48 | whole | whole | yes | same | 48 |
| `image/gimp_brush.ksy` | `image/gimp_brush/pixel.gbr` | 48 | part: 47 | part: 47 | yes | same | 48 |
| `image/gimp_brush.ksy` | `image/gimp_brush/rgba.gbr` | 92 | part: 44 | part: 44 | yes | same | 92 |
| `image/gimp_brush.ksy` | `Tests/images/gbr.gbr` | 16423 | part: 39 | part: 39 | yes | same | 16423 |
| `image/icc_4.ksy` | `icc.icc` | 132 | whole | whole | yes | same | 132 |
| `image/icc_4.ksy` | `format/icc/testdata/sRGB2014.icc` | 3024 | no match | no match | yes | - | - |
| `image/icc_4.ksy` | `Tests/icc/sRGB_v4_ICC_preference.icc` | 60960 | part: 240 | part: 240 | yes | same | 240 |
| `image/ico.ksy` | `ico.ico` | 70 | part: 22 | part: 22 | yes | same | 70 |
| `image/ico.ksy` | `testdata/akavel.ico` | 3638 | part: 38 | part: 38 | yes | same | 3638 |
| `image/ico.ksy` | `Tests/images/hopper.ico` | 1406 | part: 22 | part: 22 | yes | same | 1406 |
| `image/jpeg.ksy` | `jpeg.jpg` | 107 | whole | whole | yes | same | 107 |
| `image/jpeg.ksy` | `format/jpeg/testdata/4x4.jpg` | 160 | whole | whole | yes | same | 160 |
| `image/jpeg.ksy` | `src/image/testdata/video-001.progressive.jpeg` | 20732 | whole | whole | yes | same | 20732 |
| `image/nitf.ksy` | `autotest/gdrivers/data/nitf/rgb.ntf` | 8432 | not run: description refused: expr/method: substring, expr/string: to_i | not run: description refused: expr/method: substring, expr/string: to_i | - | - | - |
| `image/nitf.ksy` | `autotest/gdrivers/data/nitf/fake_nsif.ntf` | 1943 | not run: description refused: expr/method: substring, expr/string: to_i | not run: description refused: expr/method: substring, expr/string: to_i | - | - | - |
| `image/pcx.ksy` | `Tests/images/odd_stride.pcx` | 14313 | part: 128 | part: 128 | yes | same | 843 |
| `image/pcx.ksy` | `Tests/images/p_4_planes.pcx` | 136 | part: 128 | part: 128 | yes | same | 74 |
| `image/pcx.ksy` | `Tests/images/01r_00.pcx` | 836 | part: 128 | part: 128 | yes | same | 74 |
| `image/pcx_dcx.ksy` | `Tests/images/hopper.dcx` | 55024 | part: 12 | part: 12 | yes | same | 86 |
| `image/pif.ksy` | `test_images/colorful/colorful_BW_rle.pif` | 48 | part: 28 | part: 28 | yes | same | 48 |
| `image/pif.ksy` | `test_images/colorful/colorful_RGB16C.pif` | 156 | part: 28 | part: 28 | yes | same | 156 |
| `image/pif.ksy` | `test_images/colorful/colorful_RGB332_rle.pif` | 60 | part: 28 | part: 28 | yes | same | 60 |
| `image/png.ksy` | `png-transparent.png` | 67 | not run: description refused: expr/element of bytes, expr/method: substring, expr/method: to_s, expr/string: length | not run: description refused: expr/element of bytes, expr/method: substring, expr/method: to_s, expr/string: length | - | - | - |
| `image/png.ksy` | `image/png/atch-zlib.png` | 243 | not run: description refused: expr/element of bytes, expr/method: substring, expr/method: to_s, expr/string: length | not run: description refused: expr/element of bytes, expr/method: substring, expr/method: to_s, expr/string: length | - | - | - |
| `image/png.ksy` | `image/png/gimp-v2.10-exif-iptc-xmp-icc-thumb.png` | 9170 | not run: description refused: expr/element of bytes, expr/method: substring, expr/method: to_s, expr/string: length | not run: description refused: expr/element of bytes, expr/method: substring, expr/method: to_s, expr/string: length | - | - | - |
| `image/psx_tim.ksy` | `examples/graphics/balls/ball16c.tim` | 192 | whole | whole | yes | same | 192 |
| `image/psx_tim.ksy` | `examples/graphics/gte/texture.tim` | 16928 | part: 800 | part: 800 | yes | same | 800 |
| `image/psx_tim.ksy` | `libpsn00b/psxgpu/dbugfont.tim` | 2112 | part: 80 | part: 80 | yes | same | 80 |
| `image/tga.ksy` | `targa.tga` | 47 | part: 18 | part: 18 | yes | same | 44 |
| `image/tga.ksy` | `Tests/images/la.tga` | 7205 | part: 18 | part: 18 | yes | same | 521 |
| `image/tga.ksy` | `autotest/gdrivers/data/tga/ref_test_suite/cbw8.tga` | 8759 | part: 44 | part: 44 | yes | same | 565 |
| `image/webp.ksy` | `webp.webp` | 26 | whole | whole | yes | same | 26 |
| `image/webp.ksy` | `format/riff/testdata/4x4.webp` | 44 | whole | whole | yes | same | 44 |
| `image/webp.ksy` | `format/riff/testdata/4x4.lossless.webp` | 34 | whole | whole | yes | same | 34 |
| `image/wmf.ksy` | `WindowsMetafile.wmf` | 224 | whole | whole | yes | same | 218 |
| `image/wmf.ksy` | `Tests/images/drawing.wmf` | 610 | whole | whole | yes | same | 602 |
| `image/wmf.ksy` | `PerlMagick/t/wmf/wizard.wmf` | 14578 | whole | whole | yes | same | 14578 |
| `image/xwd.ksy` | `PerlMagick/t/x11/input.xwd` | 9862 | part: 110 | part: 110 | yes | same | 109 |
| `log/glibc_utmp.ksy` | `test_data/utmp/utmp` | 5376 | whole | whole | yes | same | 5376 |
| `log/glibc_utmp.ksy` | `test_data/utmp/wtmp.1` | 1537 | no match | no match | yes | - | - |
| `log/systemd_journal.ksy` | `test_data/systemd.journal` | 8388608 | part: 3836520 | part: 3836520 | yes | over 1 MiB | - |
| `log/windows_evt_log.ksy` | `test_data/SysEvent.Evt` | 2031616 | no match | no match | yes | - | - |
| `machine_code/code_6502.ksy` | `bin_files/6502_functional_test.bin` | 65536 | whole | whole | yes | same | 65536 |
| `macos/ds_store.ksy` | `samples/.DS_Store.ctf` | 6148 | part: 36 | part: 36 | yes | same | 1329 |
| `macos/resource_fork.ksy` | `tests/data/testfile.rsrc` | 558 | part: 256 | part: 256 | yes | same | 558 |
| `macos/resource_fork.ksy` | `tests/data/empty.rsrc` | 286 | part: 256 | part: 256 | yes | same | 286 |
| `macos/resource_fork.ksy` | `tests/data/unicode.textClipping.rsrc` | 602 | part: 256 | part: 256 | yes | same | 602 |
| `media/au.ksy` | `Lib/test/test_email/data/sndhdr.au` | 28144 | part: 34 | part: 34 | yes | same | 34 |
| `media/avi.ksy` | `AudioVideoInterleave.avi` | 5686 | whole | whole | yes | same | 5686 |
| `media/avi.ksy` | `format/riff/testdata/pcm.avi` | 14602 | whole | whole | yes | same | 14602 |
| `media/avi.ksy` | `format/riff/testdata/mp3.avi` | 6376 | no match | no match | yes | - | - |
| `media/blender_blend.ksy` | `test/models/BLEND/BlenderDefault_248.blend` | 125148 | whole | whole | yes | same | 122424 |
| `media/blender_blend.ksy` | `test/models/BLEND/BlenderDefault_250.blend` | 396964 | whole | whole | yes | same | 393494 |
| `media/blender_blend.ksy` | `test/models/BLEND/BlenderDefault_250_Compressed.blend` | 63805 | no match | no match | yes | - | - |
| `media/creative_voice_file.ksy` | `fixture/fixture.voc` | 26 | whole | whole | yes | same | 26 |
| `media/id3v1_1.ksy` | `format/id3/testdata/id3v1.mp3` | 788 | part: 0 | part: 0 | yes | same | 128 |
| `media/id3v2_3.ksy` | `fixture/fixture.mp3` | 8320 | part: 86 | part: 86 | yes | same | 86 |
| `media/id3v2_3.ksy` | `format/id3/testdata/id3v23` | 45 | part: 35 | part: 35 | yes | same | 35 |
| `media/id3v2_3.ksy` | `format/id3/testdata/ctoc` | 159 | whole | whole | yes | same | 159 |
| `media/id3v2_4.ksy` | `ext/fileinfo/tests/resources/test.mp3` | 25801 | no match | no match | yes | - | - |
| `media/id3v2_4.ksy` | `format/mp3/testdata/header-zeros-frames.mp3` | 256 | part: 35 | part: 35 | yes | same | 35 |
| `media/id3v2_4.ksy` | `format/mp3/testdata/headerfooter.mp3` | 606 | part: 51 | part: 51 | yes | same | 51 |
| `media/magicavoxel_vox.ksy` | `media/magicavoxel_vox/ball.vox` | 29298 | whole | whole | yes | same | 29298 |
| `media/ogg.ksy` | `format/ogg/testdata/vorbis.ogg` | 3655 | whole | whole | yes | same | 3655 |
| `media/ogg.ksy` | `format/ogg/testdata/opus.ogg` | 945 | whole | whole | yes | same | 945 |
| `media/ogg.ksy` | `format/ogg/testdata/flac.ogg` | 796 | whole | whole | yes | same | 796 |
| `media/quicktime_mov.ksy` | `Mpeg4.mp4` | 262 | whole | whole | yes | same | 262 |
| `media/quicktime_mov.ksy` | `format/prores/testdata/prores_frame.mov` | 28415 | whole | whole | yes | same | 28415 |
| `media/quicktime_mov.ksy` | `format/isobmff/testdata/avc.mp4` | 4320 | whole | whole | yes | same | 4320 |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/note-on.mid` | 29 | no match | no match | yes | - | - |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/sysex-message.mid` | 30 | whole | whole | yes | same | 30 |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/tempo.mid` | 29 | no match | no match | yes | - | - |
| `media/tracker_modules/fasttracker_xm_module.ksy` | `test-dev/data/format_xm_pattrunc.xm` | 768 | not run: description refused: expr/a structure as a value, expr/member of a parameter | not run: description refused: expr/a structure as a value, expr/member of a parameter | - | - | - |
| `media/tracker_modules/fasttracker_xm_module.ksy` | `test-dev/data/ft2_delay_defaults.xm` | 2614 | not run: description refused: expr/a structure as a value, expr/member of a parameter | not run: description refused: expr/a structure as a value, expr/member of a parameter | - | - | - |
| `media/tracker_modules/fasttracker_xm_module.ksy` | `test-dev/data/bidi_sync.xm` | 1690 | not run: description refused: expr/a structure as a value, expr/member of a parameter | not run: description refused: expr/a structure as a value, expr/member of a parameter | - | - | - |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/m/inside_out.s3m` | 157584 | part: 236 | part: 236 | yes | same | 156579 |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/m/mm2flash.s3m` | 57072 | part: 216 | part: 216 | yes | same | 40283 |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/format_s3m_schism.s3m` | 320 | part: 134 | part: 134 | yes | same | 301 |
| `media/vp8_duck_ivf.ksy` | `vp80-00-comprehensive-001.ivf` | 15850 | whole | whole | yes | same | 15850 |
| `media/vp8_duck_ivf.ksy` | `vp80-00-comprehensive-002.ivf` | 18055 | whole | whole | yes | same | 18055 |
| `media/vp8_duck_ivf.ksy` | `vp80-00-comprehensive-003.ivf` | 17569 | whole | whole | yes | same | 17569 |
| `media/stl.ksy` | `test/models/STL/Spider_binary.stl` | 68484 | whole | whole | yes | same | 68484 |
| `media/stl.ksy` | `format/stl/testdata/file.stl` | 284 | whole | whole | yes | same | 284 |
| `media/stl.ksy` | `test/models/STL/3DSMaxExport.STL` | 100084 | whole | whole | yes | same | 100084 |
| `media/wav.ksy` | `wav.wav` | 44 | whole | whole | yes | same | 44 |
| `media/wav.ksy` | `Lib/test/audiodata/pluck-pcm16.wav` | 13370 | whole | whole | yes | same | 13370 |
| `ml/gguf.ksy` | `models/ggml-vocab-bert-bge.gguf` | 627549 | not run: description refused: type/more than 16 values kept | not run: description refused: type/more than 16 values kept | - | - | - |
| `ml/gguf.ksy` | `models/ggml-vocab-gpt-2.gguf` | 1766807 | not run: description refused: type/more than 16 values kept | not run: description refused: type/more than 16 values kept | - | - | - |
| `network/bitcoin_transaction.ksy` | `format/bitcoin/testdata/tx_b941ddad.dat` | 359 | part: 234 | part: 234 | yes | same | 234 |
| `network/dns_packet.ksy` | `format/dns/testdata/cern-rsp` | 80 | whole | whole | yes | same | 80 |
| `network/dns_packet.ksy` | `format/dns/testdata/chained-ptr` | 65 | whole | whole | yes | same | 65 |
| `network/ethernet_frame.ksy` | `format/inet/testdata/ether8023_frame` | 178 | whole | whole | yes | same | 178 |
| `network/ipv4_packet.ksy` | `format/inet/testdata/ipv4_packet` | 996 | whole | whole | yes | same | 996 |
| `network/ipv6_packet.ksy` | `format/inet/testdata/ipv6_packet_ah_len` | 58 | whole | whole | yes | same | 58 |
| `network/ipv6_packet.ksy` | `format/inet/testdata/ipv6_packet_ext_len` | 60 | whole | whole | yes | same | 60 |
| `network/ipv6_packet.ksy` | `format/inet/testdata/ipv6_packet_hop_pad1` | 48 | whole | whole | yes | same | 48 |
| `network/microsoft_network_monitor_v2.ksy` | `test/captures/netmon_coverage.cap` | 3965 | part: 72 | part: 72 | yes | same | 3811 |
| `network/rtp_packet.ksy` | `network/rtp_packet/pcma-marker.bin` | 252 | whole | whole | yes | same | 252 |
| `network/tcp_segment.ksy` | `format/inet/testdata/tcp_segment` | 44 | whole | whole | yes | same | 44 |
| `network/tcp_segment.ksy` | `format/inet/testdata/tcp_segment_sack` | 44 | whole | whole | yes | same | 44 |
| `network/udp_datagram.ksy` | `format/inet/testdata/udp_datagram` | 144 | whole | whole | yes | same | 144 |
| `network/pcap.ksy` | `tests/02-sunrise-sunset-esp.pcap` | 1352 | whole | whole | yes | same | 1352 |
| `network/pcap.ksy` | `tests/3560_CDP.pcap` | 1272 | whole | whole | yes | same | 1272 |
| `network/pcap.ksy` | `format/pcap/testdata/ipv4frags.pcap` | 2990 | whole | whole | yes | same | 2559 |
| `security/efivar_signature_list.ksy` | `tests/machine0/data/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f` | 4801 | whole | whole | yes | same | 4801 |
| `security/efivar_signature_list.ksy` | `tests/machine1/data/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f` | 4153 | whole | whole | yes | same | 4153 |
| `security/efivar_signature_list.ksy` | `tests/machine0/data/dbx-d719b2cb-3d3a-4596-a3bc-dad00e67656f` | 3756 | whole | whole | yes | same | 3756 |
| `security/openpgp_message.ksy` | `tests/data/keys/rpm.org-rsa-2048-test.pgp` | 1183 | whole | whole | yes | same | 1183 |
| `serialization/asn1/asn1_der.ksy` | `src/crypto/x509/testdata/nist-pkits/certs/GoodCACert.crt` | 896 | whole | whole | yes | same | 896 |
| `serialization/asn1/asn1_der.ksy` | `src/crypto/x509/testdata/nist-pkits/certs/ValidGeneralizedTimenotAfterDateTest8EE.crt` | 925 | whole | whole | yes | same | 925 |
| `serialization/asn1/asn1_der.ksy` | `format/asn1/testdata/openssl.rsa.key.der` | 609 | whole | whole | yes | same | 609 |
| `serialization/bson.ksy` | `format/bson/testdata/test.bson` | 321 | whole | whole | yes | same | 294 |
| `serialization/chrome_pak.ksy` | `serialization/chrome_pak/v4.pak` | 63 | part: 39 | part: 39 | yes | same | 63 |
| `serialization/chrome_pak.ksy` | `serialization/chrome_pak/v5-utf16.pak` | 50 | part: 30 | part: 30 | yes | same | 50 |
| `serialization/chrome_pak.ksy` | `serialization/chrome_pak/v5.pak` | 64 | part: 40 | part: 40 | yes | same | 64 |
| `serialization/google_protobuf.ksy` | `format/protobuf/testdata/golden_message` | 531 | whole | whole | yes | same | 531 |
| `serialization/google_protobuf.ksy` | `format/protobuf/testdata/signed_and_nested` | 18 | whole | whole | yes | same | 18 |
| `serialization/microsoft_cfb.ksy` | `tests/images/test-ole-file.doc` | 22016 | part: 512 | part: 512 | yes | same | 1920 |
| `serialization/microsoft_cfb.ksy` | `test_data/Document.doc` | 59392 | part: 512 | part: 512 | yes | same | 3072 |
| `serialization/msgpack.ksy` | `format/msgpack/testdata/types.msgpack` | 67 | whole | whole | yes | same | 67 |
| `serialization/msgpack.ksy` | `format/msgpack/testdata/arrays.msgpack` | 103 | whole | whole | yes | same | 103 |
| `serialization/msgpack.ksy` | `format/msgpack/testdata/objects.msgpack` | 208 | whole | whole | yes | same | 208 |
| `serialization/python_pickle.ksy` | `Tests/images/gif_header_data.pkl` | 1543 | whole | whole | yes | same | 1541 |
| `text/base64` | `src/archive/zip/testdata/go-no-datadesc-sig.zip.base64` | 441 | not run: description missing | not run: description missing | - | - | - |
| `text/base64` | `src/compress/bzip2/testdata/fail-issue5747.bz2.base64` | 9771 | not run: description missing | not run: description missing | - | - | - |
| `text/base64` | `src/cmd/internal/buildid/testdata/a.elf.base64` | 17025 | not run: description missing | not run: description missing | - | - | - |
| `text/base64` | `src/debug/macho/testdata/clang-386-darwin.obj.base64` | 621 | not run: description missing | not run: description missing | - | - | - |
| `text/base64` | `test_data/syslog.base64` | 1686 | not run: description missing | not run: description missing | - | - | - |
| `text/c` | `c.c` | 10 | not run: description missing | not run: description missing | - | - | - |
| `text/c` | `Python/getversion.c` | 720 | not run: description missing | not run: description missing | - | - | - |
| `text/c` | `src/libImaging/Negative.c` | 1140 | not run: description missing | not run: description missing | - | - | - |
| `text/c` | `src/decoder_sinewave.c` | 5608 | not run: description missing | not run: description missing | - | - | - |
| `text/csv` | `autotest/ogr/data/csv/testnull.csv` | 77 | not run: description missing | not run: description missing | - | - | - |
| `text/csv` | `autotest/ogr/data/csv/only_strings.csv` | 43 | not run: description missing | not run: description missing | - | - | - |
| `text/csv` | `autotest/ogr/data/csv/header_with_line_break.csv` | 154 | not run: description missing | not run: description missing | - | - | - |
| `text/csv` | `autotest/ogr/data/csv/double_quotes_in_middle_of_field.csv` | 46 | not run: description missing | not run: description missing | - | - | - |
| `text/csv` | `autotest/ogr/data/csv/csv_with_utf8_bom.csv` | 141 | not run: description missing | not run: description missing | - | - | - |
| `text/json` | `json.json` | 1 | whole | whole | yes | same | 1 |
| `text/json` | `autotest/ogr/data/geojson/featurecollection_point.json` | 127 | whole | whole | yes | same | 104 |
| `text/json` | `autotest/ogr/data/geojson/stac_item.json` | 3121 | no match | no match | yes | - | - |
| `text/json` | `src/cmd/internal/test2json/testdata/ascii.json` | 899 | no match | no match | yes | - | - |
| `text/json` | `tests/conformance/data/NoData/NoData-pad.json` | 382 | whole | whole | yes | same | 225 |
| `text/plain` | `README.privsep` | 8181 | whole | whole | yes | same | 8008 |
| `text/plain` | `images/README` | 1086 | no match | no match | yes | - | - |
| `text/plain` | `Lib/test/cjkencodings/gb18030-utf8.txt` | 1127 | no match | no match | yes | - | - |
| `text/plain` | `README.dns` | 1615 | whole | whole | yes | same | 1568 |
| `text/yaml` | `.github/workflows/ci.yml` | 1736 | whole | whole | yes | same | 1158 |
| `text/yaml` | `.github/release-drafter.yml` | 835 | no match | no match | yes | - | - |
| `text/yaml` | `dfvfs/lib/cpio.yaml` | 4230 | no match | no match | yes | - | - |
| `windows/regf.ksy` | `images/minimal` | 8192 | whole | whole | yes | same | 7896 |
| `windows/regf.ksy` | `images/rlenvalue_test_hive` | 12288 | whole | whole | yes | same | 11980 |
| `windows/regf.ksy` | `images/special` | 8192 | whole | whole | yes | same | 7506 |
| `windows/windows_lnk_file.ksy` | `test_data/example.lnk` | 1244 | part: 316 | part: 316 | yes | same | 316 |
| `windows/windows_lnk_file.ksy` | `test_data/NeroInfoTool.lnk` | 2716 | part: 1635 | part: 1635 | yes | same | 1185 |
| `windows/windows_lnk_file.ksy` | `test_data/unpaired_surrogate.lnk` | 1103 | part: 555 | part: 555 | yes | same | 286 |
| `windows/windows_minidump.ksy` | `testdata/invalid-parameter.dmp` | 44629 | part: 32 | part: 32 | yes | same | 39880 |
| `windows/windows_minidump.ksy` | `testdata/linux-mini.dmp` | 27549 | part: 32 | part: 32 | yes | same | 26008 |
| `windows/windows_minidump.ksy` | `testdata/simple-crashpad.dmp` | 18512 | part: 32 | part: 32 | yes | same | 12680 |
| `windows/windows_resource_file.ksy` | `llvm/test/tools/llvm-cvtres/Inputs/name.res` | 92 | whole | whole | yes | same | 92 |
| `windows/windows_resource_file.ksy` | `llvm/test/tools/llvm-cvtres/Inputs/languages.res` | 452 | whole | whole | yes | same | 452 |
| `windows/windows_resource_file.ksy` | `llvm/test/tools/llvm-cvtres/Inputs/test_resource.res` | 2332 | whole | whole | yes | same | 2332 |

## Instances left out

The files that match with instances left out of their data, and how many, or why that
is not told.

| Type | File | Reference | Compiled | Left out |
|---|---|---|---|---:|
| `executable/mach_o.ksy` | `format/apple/macho/testdata/darwin_aarch64/a_dynamic` | part: 1456 | part: 1456 | 1 |
| `executable/mach_o_fat.ksy` | `format/apple/macho/testdata/darwin_fat/a_dynamic` | part: 48 | part: 48 | 1 |
| `executable/mach_o_fat.ksy` | `format/apple/macho/testdata/darwin_fat/a_static` | part: 48 | part: 48 | 1 |
| `executable/microsoft_pe.ksy` | `portableexecutable.exe` | part: 64 | part: 64 | 1 |
| `executable/microsoft_pe.ksy` | `src/debug/pe/testdata/gcc-amd64-mingw-exec` | part: 64 | part: 64 | 557 |
| `filesystem/cramfs.ksy` | `tests/inputs/cramfs.bin` | part: 76 | part: 76 | 1 |
| `filesystem/gpt_partition_table.ksy` | `test_data/gpt_in_mbr.raw` | part: 0 | part: 0 | 2 |
| `filesystem/lvm2.ksy` | `test_data/lvm.raw` | part: 4120 | part: 4120 | 2 |
| `filesystem/vfat.ksy` | `test_data/fat12.raw` | part: 62 | part: 62 | 1 |
| `font/pcf_font.ksy` | `Tests/fonts/ter-x20b.pcf` | part: 152 | part: 152 | 6 |
| `font/pcf_font.ksy` | `Tests/fonts/10x20-ISO8859-1.pcf` | part: 152 | part: 152 | 6 |
| `font/pcf_font.ksy` | `Tests/fonts/10x20-ISO8859-1-fewer-characters.pcf` | part: 152 | part: 152 | 6 |
| `image/pcx.ksy` | `Tests/images/01r_00.pcx` | part: 128 | part: 128 | 1 |
| `image/tga.ksy` | `targa.tga` | part: 18 | part: 18 | 1 |
| `log/systemd_journal.ksy` | `test_data/systemd.journal` | part: 3836520 | part: 3836520 | not told: operations nested more than 1024 deep |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/m/inside_out.s3m` | part: 236 | part: 236 | 8 |
| `media/tracker_modules/s3m.ksy` | `test-dev/data/m/mm2flash.s3m` | part: 216 | part: 216 | 29 |

## Where files that do not match stopped

The furthest byte the reference engine reached, the field being read there
as a path from the first type, an element of a repeated field by its number,
and why it could not go on.

| Type | File | Where and why |
|---|---|---|
| `archive/lzh.ksy` | `test/archives/lha213/lh5.lzh` | at byte 7035, in entries/1/file_record/header: the end comes too soon: 79 bytes wanted, 2 left |
| `archive/lzh.ksy` | `test/archives/lha255e/subdir.lzh` | at byte 70, in entries/1/file_record/header: the end comes too soon: 99 bytes wanted, 2 left |
| `archive/rar.ksy` | `rar14.rar` | at byte 0, in magic/magic1: expected the bytes 52 61 72 21 1a 07, found 52 45 7e 5e 07 00 |
| `archive/rar.ksy` | `rar5.rar` | at byte 8, in blocks: a repetition does not move: an element takes no byte; or at byte 8, in blocks: 57 bytes left where the end should be |
| `archive/zip.ksy` | `src/archive/zip/testdata/test.zip` | at byte 1017, in sections/2/body/extra/entries/0/body/access_time: the end comes too soon: 4 bytes wanted, 0 left |
| `executable/dos_mz.ksy` | `dosexecutable.exe` | at byte 32, in body: the end comes too soon: 480 bytes wanted, 32 left |
| `firmware/ines.ksy` | `format/nes/testdata/header_nes20_4_0.nes` | at byte 11, in header/reserved: expected the bytes 00 00 00 00 00, found 09 00 00 00 00 |
| `game/allegro_dat.ksy` | `examples/example.dat` | at byte 4, in dat_magic: expected the bytes 41 4c 4c 2e ("ALL."), found ef 41 4c 4c |
| `game/allegro_dat.ksy` | `examples/running.dat` | at byte 4, in dat_magic: expected the bytes 41 4c 4c 2e ("ALL."), found ef 41 4c 4c |
| `game/allegro_dat.ksy` | `demos/skater/level.dat` | at byte 4, in dat_magic: expected the bytes 41 4c 4c 2e ("ALL."), found ef 41 4c 4c |
| `game/minecraft_nbt.ksy` | `sample/emptyComp.nbt` | at byte 3, in root/payload/tags/0/type: the end comes too soon: 1 byte wanted, 0 left; or at byte 3, in root/payload, after root/payload/tags: a check does not hold |
| `image/dicom.ksy` | `dicom.dcm` | at byte 154, in elements/1, after elements/1/value_len: the end comes too soon: 152405 bytes wanted, 100 left |
| `image/icc_4.ksy` | `format/icc/testdata/sRGB2014.icc` | at byte 8, in header/version/major: expected the bytes 04, found 02 |
| `log/glibc_utmp.ksy` | `test_data/utmp/wtmp.1` | at byte 1536, in records/4: the end comes too soon: 384 bytes wanted, 1 left; or at byte 1536, in records, after records/3: 1 byte left where the end should be |
| `log/windows_evt_log.ksy` | `test_data/SysEvent.Evt` | at byte 56, in records/0/body: the end comes too soon: 6619232 bytes wanted, 2031560 left |
| `media/avi.ksy` | `format/riff/testdata/mp3.avi` | at byte 6109, in data/entries/3/data/data/entries/2/data: the end comes too soon: 53602 bytes wanted, 211 left |
| `media/blender_blend.ksy` | `test/models/BLEND/BlenderDefault_250_Compressed.blend` | at byte 0, in hdr/magic: expected the bytes 42 4c 45 4e 44 45 52 ("BLENDER"), found 1f 8b 08 00 00 00 00 |
| `media/id3v2_4.ksy` | `ext/fileinfo/tests/resources/test.mp3` | at byte 98, in tag/frames, after tag/frames/1: a check does not hold; or at byte 98, in tag/padding/padding: a length or a count of -10 |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/note-on.mid` | at byte 29, in tracks/0/events/event/2/v_time/groups, after tracks/0/events/event/2/v_time/groups/0: a check does not hold; or at byte 29, in tracks/0/events/event/2/event_header: the end comes too soon: 1 byte wanted, 0 left |
| `media/standard_midi_file.ksy` | `format/midi/testdata/events/tempo.mid` | at byte 29, in tracks/0/events/event/1/v_time/groups/0/has_next: the end comes too soon: 1 byte wanted, 0 left; or at byte 29, in tracks/0/events/event/1/v_time, after tracks/0/events/event/1/v_time/groups: a check does not hold; or at byte 29, in tracks/1/magic: the end comes too soon: 4 bytes wanted, 0 left |
| `text/json` | `autotest/ogr/data/geojson/stac_item.json` | at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/object: expected the bytes 7b ("{"), found 5d ("]"); or at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/array: expected the bytes 5b ("["), found 5d ("]"); or at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/string: expected the bytes 22 ("""), found 5d ("]"); or at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/number: expected the bytes 2d ("-"), found 5d ("]"); or at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/number: expected the bytes 30 ("0"), found 5d ("]"); or at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/number: the byte 5d is not one of [31-39]; or at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/literal: expected the bytes 74 72 75 65 ("true"), found 5d 2c 0a 20; or at byte 146, in value/object/members/others/1/next/value/array/items/others/0/next/literal: expected the bytes 66 61 6c 73 65 ("false"), found 5d 2c 0a 20 20 |
| `text/json` | `src/cmd/internal/test2json/testdata/ascii.json` | at byte 19, after value: found what must not be there |
| `text/plain` | `images/README` | at byte 864, in lines/22, after lines/22/line: expected the bytes 0d 0a, found c3 a4; or at byte 864, in lines/22, after lines/22/line: expected the bytes 0a, found c3; or at byte 864, after line: found what must not be there |
| `text/plain` | `Lib/test/cjkencodings/gb18030-utf8.txt` | at byte 6, in lines/0, after lines/0/line: expected the bytes 0d 0a, found ef bc; or at byte 6, in lines/0, after lines/0/line: expected the bytes 0a, found ef; or at byte 6, after line: found what must not be there |
| `text/yaml` | `.github/release-drafter.yml` | at byte 742, in map/value: expected the bytes 27 ("'"), found 7c ("\|"); or at byte 742, in map/value: expected the bytes 22 ("""), found 7c ("\|"); or at byte 742, in map/value: found what must not be there; or at byte 742, in map/comment: expected the bytes 23 ("#"), found 7c ("\|"); or at byte 742, in map, after map/key: expected the bytes 0d 0a, found 7c 0a; or at byte 742, in map, after map/key: expected the bytes 0a, found 7c ("\|"); or at byte 742, in map, after map/key: found what must not be there |
| `text/yaml` | `dfvfs/lib/cpio.yaml` | at byte 118, in map/value: expected the bytes 27 ("'"), found 5b ("["); or at byte 118, in map/value: expected the bytes 22 ("""), found 5b ("["); or at byte 118, in map/value: found what must not be there; or at byte 118, in map/comment: expected the bytes 23 ("#"), found 5b ("["); or at byte 118, in map, after map/key: expected the bytes 0d 0a, found 5b 22 ("[""); or at byte 118, in map, after map/key: expected the bytes 0a, found 5b ("["); or at byte 118, in map, after map/key: found what must not be there |

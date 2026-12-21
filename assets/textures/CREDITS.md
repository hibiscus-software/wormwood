# Texture credits

Every texture shipped in this repository is listed here. Sources are limited
to CC0 assets from [Poly Haven](https://polyhaven.com) and
[ambientCG](https://ambientcg.com); the only exception is astronomical imagery
(moon, star map) from NASA, which is public domain and marked as such.

Untouched downloads live in `assets/source/`, are fetched with
`tools/fetch_textures` from `assets/textures/manifest.ron`. Neither they nor
the generated KTX2 files are committed: they stay local and are rebuilt with
the tools (see `docs/decisions/0006-textures-local.md`).

| Asset | Source URL | License | Resolution downloaded |
| ----- | ---------- | ------- | --------------------- |
| Grass Ground (`grass_ground`), Poly Haven, by Charlotte Baglioni; 2.51 m scan. Ground under the grass | https://polyhaven.com/a/grass_ground | CC0 | 16k (16384 × 16384) PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Brown Mud 02 (`brown_mud_02`), Poly Haven, by Rob Tuytel; 1.30 m scan. Damp soil, thin cover and bare ground | https://polyhaven.com/a/brown_mud_02 | CC0 | 8k (8192 × 8192) PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Brown Mud 03 (`brown_mud_03`), Poly Haven, by Rob Tuytel; 1.30 m scan. Wet mud in hollows | https://polyhaven.com/a/brown_mud_03 | CC0 | 8k (8192 × 8192) PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Grass Medium 01 (`grass_medium_01`), Poly Haven, photography Rob Tuytel, modelling Rico Cilliers. Texture atlas only (no geometry): grass blade surface | https://polyhaven.com/a/grass_medium_01 | CC0 | 8k (8192 × 8192) PNG: Diffuse, dry_diff, nor_gl, Rough, AO, Alpha (largest offered) |
| CGI Moon Kit: LROC colour mosaic (`lroc_color_16bit_srgb.tif`), NASA SVS 4720 | https://svs.gsfc.nasa.gov/4720 (file: https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004700/a004720/lroc_color_16bit_srgb.tif) | Public domain (NASA) | 27360 × 13680, 16-bit sRGB TIFF (largest offered) |
| CGI Moon Kit: LOLA displacement map (`ldem_64.tif`), NASA SVS 4720 | https://svs.gsfc.nasa.gov/4720 (file: https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004700/a004720/ldem_64.tif) | Public domain (NASA) | 23040 × 11520 (64 px/deg), float32 km TIFF (largest offered) |
| Deep Star Maps 2020: Milky Way without Hipparcos/Tycho stars (`milkyway_2020_64k.exr`), NASA SVS 4851 | https://svs.gsfc.nasa.gov/4851 (file: https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004800/a004851/milkyway_2020_64k.exr) | Public domain (NASA) | 65536 × 32768, half-float EXR (largest offered), 3,951,844,673 bytes |
| Yale Bright Star Catalogue, 5th revised ed. (`heasarc_bsc5p.tdat.gz`), HEASARC table BSC5P. **Data, not a texture**: star positions, V magnitudes and B−V colours baked into the star map | https://heasarc.gsfc.nasa.gov/W3Browse/star-catalog/bsc5p.html (file: https://heasarc.gsfc.nasa.gov/FTP/heasarc/dbase/tdat_files/heasarc_bsc5p.tdat.gz) | Public data, NASA HEASARC | 9110 rows, gzipped TDAT, 913,895 bytes |

NASA imagery credit: NASA's Scientific Visualization Studio. Moon Kit: LRO
LROC (Arizona State University) and LOLA (NASA GSFC) data; Milky Way map: Gaia
DR2 data, with the Hipparcos-2 and Tycho-2 stars left out. The map is in
celestial (equatorial) coordinates, centred on 0h right ascension, with RA
increasing to the left.

Bright Star Catalogue: Hoffleit, D. & Warren, W. H. Jr. (1991), *The Bright
Star Catalogue, 5th Revised Ed.* (Preliminary Version), Yale University
Observatory / NASA ADC (catalogue V/50), served by NASA's HEASARC. It is
catalogue data, not imagery; `compress_textures` renders it into the star map.

Poly Haven assets are CC0 (https://polyhaven.com/license); the authors are
credited above as a courtesy.

### Processed outputs

`tools/compress_textures` builds these from the sources above (jobs in
`assets/textures/compress.ron`); each has a full mip chain and one file per
quality tier (`low`, `medium`, `high`, `ultra`):

| Output | From | Format | Tier widths |
| ------ | ---- | ------ | ----------- |
| `assets/textures/sky/moon_albedo.<tier>.ktx2` | `lroc_color_16bit_srgb.tif` | BC7 sRGB | 1024, 2048, 4096, 16384 |
| `assets/textures/sky/moon_normal.<tier>.ktx2` | `ldem_64.tif` | BC5 UNORM (tangent-space normals, east/north) | 1024, 2048, 4096, 16384 |
| `assets/textures/sky/stars.<tier>.ktx2` | `milkyway_2020_64k.exr` + `heasarc_bsc5p.tdat.gz` (baked) | BC6H UFLOAT, cd/m² × 100 | 2048, 4096, 8192, 16384 |
| `assets/textures/sky/stars.calibration.ron` | the same bake | RON: cd/m² per stored unit (0.01), faint anchor, sky integrals, self-check photometry | baked at 16384 |
| `assets/textures/ground/ground_turf_{albedo,normal,pack}.<tier>.ktx2` | `grass_ground` | BC7 sRGB albedo; BC5 normal (renormalised per mip); BC7 UNORM pack (R roughness, G AO, B height) | 1024, 2048, 4096, 16384 |
| `assets/textures/ground/ground_soil_{albedo,normal,pack}.<tier>.ktx2` | `brown_mud_02` | as above | 1024, 2048, 4096, 8192 |
| `assets/textures/ground/ground_mud_{albedo,normal,pack}.<tier>.ktx2` | `brown_mud_03` | as above | 1024, 2048, 4096, 8192 |
| `assets/textures/grass/blade_{albedo,dry,normal,pack}.<tier>.ktx2` | `grass_medium_01` atlas: two straight runs of single blades (x 6444 and 6651, 13 px wide, rows 1700 to 4772), cut into six 1024-row strips | BC7 sRGB albedo (living and dry); BC5 normal; BC7 UNORM pack (R roughness, G AO, B alpha) | 96 × 1024 on every tier |

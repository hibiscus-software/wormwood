# Texture credits

Every texture shipped in this repository is listed here. Sources are limited
to CC0 assets from [Poly Haven](https://polyhaven.com) and
[ambientCG](https://ambientcg.com); the only exception is astronomical imagery
(moon, star map) from NASA, which is public domain and marked as such.

Untouched downloads live in `assets/source/`, are fetched with
`tools/fetch_textures` from `assets/textures/manifest.ron`, and are stored in
Git LFS.

| Asset | Source URL | License | Resolution downloaded |
| ----- | ---------- | ------- | --------------------- |
| CGI Moon Kit: LROC colour mosaic (`lroc_color_16bit_srgb.tif`), NASA SVS 4720 | https://svs.gsfc.nasa.gov/4720 (file: https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004700/a004720/lroc_color_16bit_srgb.tif) | Public domain (NASA) | 27360 × 13680, 16-bit sRGB TIFF (largest offered) |
| CGI Moon Kit: LOLA displacement map (`ldem_64.tif`), NASA SVS 4720 | https://svs.gsfc.nasa.gov/4720 (file: https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004700/a004720/ldem_64.tif) | Public domain (NASA) | 23040 × 11520 (64 px/deg), float32 km TIFF (largest offered) |
| Deep Star Maps 2020 (`starmap_2020_64k.exr`), NASA SVS 4851 | https://svs.gsfc.nasa.gov/4851 (file: https://assets.science.nasa.gov/content/dam/science/cds/svs/a000000/a004800/a004851/starmap_2020_64k.exr) | Public domain (NASA) | 65536 × 32768, half-float EXR (largest offered) |

NASA imagery credit: NASA's Scientific Visualization Studio. Moon Kit: LRO
LROC (Arizona State University) and LOLA (NASA GSFC) data; star map: Hipparcos-2,
Tycho-2 and Gaia DR2 catalogues. The star map is in celestial (equatorial)
coordinates, centred on 0h right ascension, with RA increasing to the left.

### Processed outputs

`tools/compress_textures` builds these from the sources above (jobs in
`assets/textures/compress.ron`); each has a full mip chain and one file per
quality tier (`low`, `medium`, `high`, `ultra`):

| Output | From | Format | Tier widths |
| ------ | ---- | ------ | ----------- |
| `assets/textures/sky/moon_albedo.<tier>.ktx2` | `lroc_color_16bit_srgb.tif` | BC7 sRGB | 1024, 2048, 4096, 16384 |
| `assets/textures/sky/moon_normal.<tier>.ktx2` | `ldem_64.tif` | BC5 UNORM (tangent-space normals, east/north) | 1024, 2048, 4096, 16384 |
| `assets/textures/sky/stars.<tier>.ktx2` | `starmap_2020_64k.exr` | BC6H UFLOAT | 2048, 4096, 8192, 16384 |

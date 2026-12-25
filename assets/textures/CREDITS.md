# Texture credits

Every texture shipped in this repository is listed here. Sources are limited
to CC0 assets from [Poly Haven](https://polyhaven.com) and
[ambientCG](https://ambientcg.com); the only exception is astronomical imagery
(moon, star map) from NASA, which is public domain and marked as such, and
one CC0 scan from [cgbookcase](https://www.cgbookcase.com) (birch bark, which
neither site has; allowed by Cody for stage 08).

Untouched downloads live in `assets/source/`, are fetched with
`tools/fetch_textures` from `assets/textures/manifest.ron`. Neither they nor
the generated KTX2 files are committed: they stay local and are rebuilt with
the tools (see `docs/decisions/0006-textures-local.md`).

| Asset | Source URL | License | Resolution downloaded |
| ----- | ---------- | ------- | --------------------- |
| Grass Ground (`grass_ground`), Poly Haven, by Charlotte Baglioni; 2.51 m scan. Ground under the grass | https://polyhaven.com/a/grass_ground | CC0 | 16k (16384 × 16384) PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Brown Mud 02 (`brown_mud_02`), Poly Haven, by Rob Tuytel; 1.30 m scan. Damp soil, thin cover and bare ground | https://polyhaven.com/a/brown_mud_02 | CC0 | 8k (8192 × 8192) PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Brown Mud 03 (`brown_mud_03`), Poly Haven, by Rob Tuytel; 1.30 m scan. Wet mud in hollows | https://polyhaven.com/a/brown_mud_03 | CC0 | 8k (8192 × 8192) PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| `asphalt_02`, Poly Haven; 3.0 m scan. Asphalt of Plant Road and Bridge Street (handoff M2) | https://polyhaven.com/a/asphalt_02 | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered, as listed 2026-12-24) |
| `asphalt_04`, Poly Haven; 4.0 m scan. Asphalt of the town's side streets (handoff M2) | https://polyhaven.com/a/asphalt_04 | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (16k is offered; 8k taken, the ground arrays' largest tier, see decision 0041) |
| `tarred_gravel`, Poly Haven; 2.2 m scan. Patched and broken asphalt (handoff M2) | https://polyhaven.com/a/tarred_gravel | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered, as listed 2026-12-24) |
| `gravel_road`, Poly Haven; 2.0 m scan. Gravel shoulders (handoff M2) | https://polyhaven.com/a/gravel_road | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (16k is offered; 8k taken, the ground arrays' largest tier, see decision 0041) |
| `gravelly_sand`, Poly Haven; 2.5 m scan. Shoulder to verge, yards, sandbars (handoff M2) | https://polyhaven.com/a/gravelly_sand | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (16k is offered; 8k taken, the ground arrays' largest tier, see decision 0041) |
| `dry_mud_field_001`, Poly Haven; 3.0 m scan. Dirt tracks, dry (handoff M2) | https://polyhaven.com/a/dry_mud_field_001 | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (16k is offered; 8k taken, the ground arrays' largest tier, see decision 0041) |
| `muddy_tracks`, Poly Haven; 2.25 m scan. Dirt tracks, wet stretches (handoff M2) | https://polyhaven.com/a/muddy_tracks | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered, as listed 2026-12-24) |
| `forrest_sand_01`, Poly Haven; 2.0 m scan. The forest track and the pine forest's floor (handoff M2) | https://polyhaven.com/a/forrest_sand_01 | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered, as listed 2026-12-24) |
| `forest_ground_06`, Poly Haven; 2.1 m scan. Footpaths (handoff M2) | https://polyhaven.com/a/forest_ground_06 | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered, as listed 2026-12-24) |
| `forest_floor`, Poly Haven; 2.1 m scan. The mixed forest's floor (handoff M2) | https://polyhaven.com/a/forest_floor | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered, as listed 2026-12-24) |
| `dry_decay_leaves`, Poly Haven; 2.0 m scan. The mixed forest's deep leaf litter (handoff M2) | https://polyhaven.com/a/dry_decay_leaves | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (16k is offered; 8k taken, the ground arrays' largest tier, see decision 0041) |
| `farm_soil`, Poly Haven; 2.0 m scan. Fields (handoff M2) | https://polyhaven.com/a/farm_soil | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered, as listed 2026-12-24) |
| `cobblestone_pavement`, Poly Haven; 2.5 m scan. Market Square (laid by B6) (handoff M2) | https://polyhaven.com/a/cobblestone_pavement | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (16k is offered; 8k taken, the ground arrays' largest tier, see decision 0041) |
| Grass Medium 01 (`grass_medium_01`), Poly Haven, photography Rob Tuytel, modelling Rico Cilliers. Texture atlas only (no geometry): grass blade surface | https://polyhaven.com/a/grass_medium_01 | CC0 | 8k (8192 × 8192) PNG: Diffuse, dry_diff, nor_gl, Rough, AO, Alpha (largest offered) |
| Pine Bark (`pine_bark`), Poly Haven; 2.0 m scan. Scots pine lower trunk | https://polyhaven.com/a/pine_bark | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Jolcham Oak Bark 01 (`jolcham_oak_bark_01`), Poly Haven. Black alder trunk (stand-in) | https://polyhaven.com/a/jolcham_oak_bark_01 | CC0 | 8k (8192 × 16384) PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Tree Bark 03 (`tree_bark_03`), Poly Haven; 1.0 m scan. Old aspen base | https://polyhaven.com/a/tree_bark_03 | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Bark Willow 02 (`bark_willow_02`), Poly Haven; 2.15 m scan. Willow trunk | https://polyhaven.com/a/bark_willow_02 | CC0 | 8k PNG: Diffuse, nor_gl, Rough, AO, Displacement (largest offered) |
| Pine Tree 01 (`pine_tree_01`), Poly Haven. Twig texture atlas only (no geometry): Scots pine needles | https://polyhaven.com/a/pine_tree_01 | CC0 | 8k PNG: twig_diff, twig_nor_gl, twig_rough, twig_ao, twig_alpha, twig_mask (largest offered) |
| Overcast Soil (Pure Sky) (`overcast_soil_puresky`), Poly Haven, original by Sergej Majboroda, sky edit by Jarod Guest. Light for the character review renders (`tools/metahuman/blender/review.py`); not shipped with the game | https://polyhaven.com/a/overcast_soil_puresky | CC0 | 8k (8192 × 4096) EXR (16k is offered; 8k is enough to light by) |
| Bark 012 (`Bark012`), ambientCG. Pedunculate oak trunk | https://ambientcg.com/a/Bark012 | CC0 | 8K-PNG (largest offered) |
| Bark 005 (`Bark005`), ambientCG. Aspen upper trunk | https://ambientcg.com/a/Bark005 | CC0 | 8K-PNG (largest offered) |
| Leaf Set 016 (`LeafSet016`), ambientCG. Oak leaves, green | https://ambientcg.com/a/LeafSet016 | CC0 | 8K-PNG (largest offered) |
| Leaf Set 012 (`LeafSet012`), ambientCG. Oak leaves, brown | https://ambientcg.com/a/LeafSet012 | CC0 | 16K-PNG (largest offered) |
| Leaf Set 014 (`LeafSet014`), ambientCG. Leaf surface for birch, green; re-outlined by `compress_textures` | https://ambientcg.com/a/LeafSet014 | CC0 | 8K-PNG (largest offered) |
| Leaf Set 007 (`LeafSet007`), ambientCG. Leaf surface for birch, yellow; re-outlined | https://ambientcg.com/a/LeafSet007 | CC0 | 8K-PNG (largest offered) |
| Leaf Set 009 (`LeafSet009`), ambientCG. Leaf surface for aspen; re-outlined | https://ambientcg.com/a/LeafSet009 | CC0 | 8K-PNG (largest offered) |
| Leaf Set 024 (`LeafSet024`), ambientCG. Leaf surface for alder and hazel; re-outlined | https://ambientcg.com/a/LeafSet024 | CC0 | 8K-PNG (largest offered) |
| Leaf Set 022 (`LeafSet022`), ambientCG. Leaf surface for willow; re-outlined | https://ambientcg.com/a/LeafSet022 | CC0 | 8K-PNG (largest offered) |
| Birch Bark 01 (`BirchBark01`), cgbookcase; scanned. Silver birch trunk. Downloaded by hand | https://www.cgbookcase.com/textures/birch-bark-01 | CC0 | 6K (largest offered): Base Color, Normal, Roughness, Height, AO |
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
| `assets/textures/ground/ground_{albedo,normal,pack}.<tier>.ktx2` | the 16 ground scans, a layer each, in the order of the `ground_*` jobs: `grass_ground`, `brown_mud_02`, `brown_mud_03`, then the 13 of handoff M2 | Texture arrays. BC7 sRGB albedo; BC5 normal (renormalised per mip); BC7 UNORM pack (R roughness, G AO, B height) | 1024, 2048, 4096, 8192 |
| `assets/textures/vegetation/bark_{pine,oak,alder,aspen,aspen_old,willow}_{albedo,normal,pack}.<tier>.ktx2` | `pine_bark`, `Bark012`, `jolcham_oak_bark_01`, `Bark005`, `tree_bark_03`, `bark_willow_02` | BC7 sRGB albedo; BC5 normal (OpenGL); BC7 UNORM pack (R ambient occlusion, G roughness, B height) | 1024, 2048, 4096, 8192 |
| `assets/textures/vegetation/bark_birch_{albedo,normal,pack}.<tier>.ktx2` | `BirchBark01` (normal map converted from DirectX) | as above | 768, 1536, 3072, 3072 |
| `assets/textures/vegetation/leaf_{birch,birch_yellow,oak,oak_brown,aspen,alder,willow}_{albedo,normal,pack}.<tier>.ktx2` | `LeafSet014`, `LeafSet007`, `LeafSet016`, `LeafSet012`, `LeafSet009`, `LeafSet024`, `LeafSet022`: leaf atlases built by `compress_textures` (`leaves` jobs). The scan's leaves are cut out, stood upright, reshaped to the species' outline (all but the oaks) and composed into twig sprays, six to an atlas | BC7 sRGB albedo; BC5 normal; BC7 UNORM pack (R roughness, G height, B opacity) | an eighth, a quarter, half and all of the atlas (2580 to 4428 wide, 4096 high) |
| `assets/textures/vegetation/leaf_pine_{albedo,normal,pack}.<tier>.ktx2` | `pine_tree_01` twig atlas: its two needle sprays, cut out and stood upright | as above, pack G ambient occlusion | 356, 716, 1432, 2864 |
| `assets/textures/vegetation/impostors/<plant>_{albedo,normal,pack}.<tier>.ktx2` | Rendered by `tools/bake_impostors` from our own generated plant models and the bark and leaf sets above (8 views of each plant); nothing else goes in | BC7 sRGB albedo; BC5 normal (in each view's axes); BC7 UNORM pack (R sky visibility, G leaf share, B opacity) | 512, 512, 1024, 2048 wide (4 by 2 views) |
| `assets/source/vegetation/plain/*.png` | Plain copies of the bark albedo, leaf albedo and leaf pack maps above, at most 1024 wide, written by `compress_textures` for the impostor baker | PNG | up to 1024 |
| `assets/textures/grass/blade_{albedo,dry,normal,pack}.<tier>.ktx2` | `grass_medium_01` atlas: two straight runs of single blades (x 6444 and 6651, 13 px wide, rows 1700 to 4772), cut into six 1024-row strips | BC7 sRGB albedo (living and dry); BC5 normal; BC7 UNORM pack (R roughness, G AO, B alpha) | 96 × 1024 on every tier |

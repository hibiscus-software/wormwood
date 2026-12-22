# 0009c — MetaHuman pipeline pilot

Handoff 09c. Written before the code; each section is corrected as its step
is built. The number follows the handoff, not the sequence of this folder
(`0009` is the clouds note).

Status: **steps 1 to 4 done** (plan; the character builds from the preset,
exports and converts to `.glb` with one command). Steps 5 and 6 follow.

## Why

The MakeHuman route gave a sound structure but skin and hair Cody rejected as
unrealistic. Cody agreed to MetaHuman if the whole process can be scripted.
This pilot builds ONE male character to prove that. No female, variations or
library until Cody has reviewed the result.

## Versions (read from the machine, 2026-12-21)

| What | Version | How it was read |
| --- | --- | --- |
| Unreal Engine | 5.8.4, changelist 58902052, branch `++UE5+Release-5.8` | `Engine/Build/Build.version` |
| Editor Python | 3.11.8 | project log |
| MetaHuman Creator plugin (`MetaHumanCharacter`) | 1.0.0, Beta | its `.uplugin` |
| MetaHuman Generator plugin | 1.0, Experimental | its `.uplugin` |
| Blender | 4.4.3 | `blender --background --version` |
| Bevy / Avian | 0.20.1 / 0.8 | `Cargo.toml` |

The engine path comes from the launcher's `LauncherInstalled.dat` and the
registry key `HKLM\SOFTWARE\EpicGames\Unreal Engine\5.8`. Machine paths are in
the gitignored `tools/metahuman/local.ron`; `local.example.ron` is committed.

## Licence

**What could be read.** Neither primary text could be read by tool:
`metahuman.com/license` (and `metahuman.com/ai-info`) redirect to an Epic
sign-in, and the Unreal Engine EULA page refuses automated requests. The
engine install ships no copy of the EULA. So nothing below is quoted from
Epic's terms, and no clause is quoted here.

**What secondary sources say** (search summaries of Epic's pages and of press
coverage; not verified against the text):

- Since Unreal Engine 5.6, MetaHuman is covered by the standard Unreal Engine
  EULA; there is no separate MetaHuman licence.
- Epic's FAQ is reported to say characters may be used outside Unreal, in
  other engines, as non-engine products, free below 1 million USD a year in
  revenue.
- On redistribution the sources disagree. Some point to the EULA's general
  limits on passing licensed content on in editable form; one mentions a
  content addendum that would keep some content Unreal-only. None was
  confirmed.
- On AI training the sources disagree too: Epic announced in late October
  2026 that the EULA's AI-training restrictions were removed, while the
  MetaHuman licence page was reported to still show the older wording.

**Cody's decision (2026-12-21).** Cody read the licensing himself and
approved both the use in this engine and committing MetaHuman-derived files
to this repository; they do not need to be gitignored. This replaces the
handoff's "keep them gitignored until Cody answers". Consequences:

- Converted models and textures are committed through Git LFS
  (`.gitattributes` already routes `.glb` and image files).
- Raw Unreal exports stay local under `assets/source/metahuman/` only because
  that whole folder is already ignored (large, and rebuilt by tool).
- The project keeps its own rule of not using MetaHuman content to train AI
  models, whatever the EULA now allows.
- Open for Cody, not blocking: the clause he relied on is not recorded here
  because it could not be read by tool. Adding its number and date to this
  note would make the record complete.

## Preflight results

1. **Engine.** 5.8.4, `Engine/Binaries/Win64/UnrealEditor-Cmd.exe` present.
2. **Plugins.** The `.uproject` names only `MetaHumanGenerator`,
   `MetaHumanCharacter` and `ModelingToolsEditorMode`; the rest of the
   handoff's list arrives as dependencies or engine defaults. The log shows
   `PythonScriptPlugin`, `EditorScriptingUtilities`, `GeometryScripting`,
   `SequencerScripting`, `HairStrands` and `MetaHumanSDK` mounting, and a
   probe script found `MetaHumanCharacterEditorSubsystem` available and the
   optional MetaHuman content installed.
3. **MetaHuman Generator.** Its Python toolset wraps the same subsystem and
   offers only: create an asset, body shape (masculine/feminine, fat,
   muscularity, height), skin tone (two values) and eye colour (two values).
   It has nothing for grooms, face sculpting, textures, rigging, assembly or
   export. **Choice:** use the MetaHuman Creator Python API directly for
   every step, and borrow two things from the Generator: its way of driving
   the four body constraints by name with their own ranges, and
   `reset_neck_to_body` after a body change.
4. **Epic sign-in.** Works with nobody present. The first auto-rigging
   request started the sign-in; the log shows about two minutes of refused
   token requests and then `Login complete: EOS_Success` from the editor's
   stored session, with no prompt. No credentials were handled.
5. **Headless.** Two modes were tried, with the editor closed.
   - The commandlet (`UnrealEditor-Cmd.exe <project> -run=pythonscript
     -script="<file> <args>"`) starts in 9 to 22 s and returns an exit code.
     It is enough for reading the API, creating the character, body, skin,
     eyes, grooms, **sign-in, auto-rigging and the 8K texture download**. It
     is **not** enough for the build: assembly ends with a material bake
     through the TextureGraph plugin, which refuses to start without Slate
     and rendering (`TextureGraphEngine.cpp`, `SetRunEngine`), so the build
     failed with "TextureGraph engine is not initialised" and "Failed to
     generated pre-baked groom textures". `-AllowCommandletRendering` does
     not change that. Paths must use forward slashes: the commandlet reads
     `\052` in a Windows path as an escape.
   - The full editor (`UnrealEditor.exe <project>
     -ExecutePythonScript="<file> <args>"`) opens a window, runs the script
     once assets are loaded and closes by itself. No clicks. A script error
     is only logged, not returned as an exit code, so `run.py` reads success
     from the report the script writes. **This is the mode the pipeline
     uses** for both Unreal stages. A whole build takes about six minutes.
   - Quoting. The value must reach the editor as one quoted string whose
     inner quotes are written `\\\"` on the raw command line. With plain
     nested quotes the editor reads an empty script name, runs nothing and
     stays open: the first full-editor run idled for seven hours that way.
     `run.py` builds the line by hand and stops an Unreal stage after one
     hour.
   - `build_meta_human` tells little either way. In the commandlet it
     returns normally when assembly fails. In the editor it raises on errors
     logged while copying the shared Control Rig assets ("Cannot break link
     ... RerouteNode") although the log says "MetaHuman Character assembly
     succeeded". So the build script clears the build folder first, keeps
     whatever the call raised as `logged_errors` in the report, and passes
     the build only if skeletal meshes exist under the build folder.
   - `EditorAssetLibrary.delete_directory` returns False when it removed the
     assets but left the empty folder; the script checks what is left.
   - The face mesh asks for two renderer settings
     (`r.GPUSkin.Support16BitBoneIndex`, `r.GPUSkin.UnlimitedBoneInfluences`)
     and the editor prompts for them on every start. `run.py` adds them to
     the Unreal project's `Config/DefaultEngine.ini`. They affect Unreal's
     own viewport, not the export.
6. **Blender.** Runs headless.
7. **API, read from the install.** The examples and `test_*.py` files under
   `Engine/Plugins/MetaHuman/MetaHumanCharacter/Content/Python/`, the
   Generator toolset, Epic's "MetaHuman Creator Python Scripting" page, and a
   `dir()` probe of the live classes. What the pipeline uses:
   - create: `AssetTools.create_asset` with `MetaHumanCharacterFactoryNew`;
   - edit scope: `try_add_object_to_edit` / `remove_object_to_edit`;
   - body: `get_body_constraints`, `set_body_constraints`,
     `commit_body_state`;
   - face: `get_face_landmarks`, `translate_face_landmarks`,
     `get_face_model_coefficients`, `set_face_model_coefficients`,
     `commit_face_state`;
   - skin: `MetaHumanCharacterSkinSettings` (`skin.u`, `skin.v`, texture
     indices, roughness, freckles, accents), `commit_skin_settings`;
   - eyes: `MetaHumanCharacterEyesSettings` (iris pattern 1 to 9, primary and
     secondary colour as two values each), `commit_eyes_settings`;
   - grooms: wardrobe items for the slots Hair, Eyebrows, Beard, Mustache,
     Eyelashes, Peachfuzz, added with `try_add_item_from_wardrobe_item` and
     selected with `try_add_slot_selection`; colour through instance
     parameters (`Melanin` and others) after `assemble_for_preview`;
   - cloud: `request_texture_sources`, `request_auto_rigging`, both with
     `blocking = True`, `report_progress = False` (the documented batch
     pattern); rig type `JOINTS_ONLY` or `JOINTS_AND_BLEND_SHAPES`;
   - build: `build_meta_human` with pipeline `CINEMATIC`, `OPTIMIZED` or
     `UEFN` and quality `LOW` to `CINEMATIC`;
   - export: `MetaHumanCharacterExportBlueprintLibrary.export_dcc` (to disk),
     `export_dna` (to disk or project), `export_geometry` and
     `export_materials` (into the project only).
   The 5.8 renames affect only body conforming, which the pilot does not use.

## Found while building (step 2)

- **Body.** 30 constraints. `Height` is in centimetres (135 to 220). `Fat`,
  `Masculine/Feminine` and `Muscularity` run over their own symmetric ranges
  (about ±2.75, ±2.0, ±2.32), so the preset gives them as 0 to 1 and the
  script maps them, the way Epic's Generator toolset does. The other 26 are
  body measurements in centimetres and can be pinned by name under
  `body.measurements`. The pilot's 180 cm request measured back as 180.0.
- **Face.** 79 landmarks, moved with `translate_face_landmarks`; the full
  face state is 1397 values. `face_evaluation_settings` (global delta, head
  scale) is read-only from Python and has no commit function, so it is not in
  the preset. The pilot face is the default head with the preset's skin
  texture; landmark offsets go under `face.landmark_deltas` (index to XYZ).
- **Textures.** Each of the eight source maps (face and body albedo, normal,
  cavity; face animated maps; body masks) is requested at `Res2k`, `Res4k`
  or `Res8k`. The preset asks for 8K on all of them (project texture rule).
- **Groom colour.** Groom instance parameters (`Melanin` and others) exist
  only once the collection is assembled; before that the query fails with
  "the Collection is not built". The script tries after the cloud steps and
  again after the build; both times every groom offered no parameters, in the
  commandlet and in the full editor. **Hair colour is therefore not set in
  Unreal by this pipeline.** The preset keeps the values (`Melanin`,
  `Redness`) and step 4 applies them as material parameters, which is where
  the engine needs them anyway.
- **What the build writes** (pipeline `OPTIMIZED`, quality `HIGH`, 507 MB
  under `/Game/Wormwood/Built`): 3 skeletal meshes (body, face, and one
  shared), 2 skeletons, 114 textures, 36 material instances, 5 grooms with
  bindings, 32 static meshes. Body and face come with baked textures (base
  colour, normal, scatter, and a packed specular/roughness map), eyes and
  teeth likewise. Hair, beard, moustache and brows each have card meshes for
  LOD0 to LOD4; hair and beard also have a "helmet" mesh for LOD5 to LOD7.
  Lashes are part of the face mesh. Peachfuzz produced no built groom.
- **Sign-in order.** The engine's own message says to auto-rig before
  downloading textures, because the first rigging request is what starts
  the sign-in. The script rigs first.

## What leaves Unreal (step 3)

`python tools/metahuman/run.py export` wrote 205 files, 2.0 GB, to
`assets/source/metahuman/pilot_male/` in about two minutes, first run, no
clicks. `export_report.json` lists every file with its size and every asset
that has no file form (materials, material functions, Control Rigs, anim
blueprints: 144 of them). All figures below were read back by importing the
FBX files into Blender 4.4.3 headless.

- **Hair: cards and meshes leave, strands do not.** The engine has no groom
  exporter (the HairStrands plugin only imports Alembic), and the export
  task for a `GroomAsset` to `.abc` wrote nothing. What does leave, as FBX:

  | groom | cards LOD0 to LOD4 (triangles at LOD0, LOD2, LOD4) | meshes LOD5 to LOD7 | textures |
  | --- | --- | --- | --- |
  | hair | 31,488 / 11,342 / 3,694 | "helmet", 940 at LOD5 | 5 |
  | beard | 9,962 at LOD0 | helmet | 5 |
  | moustache | 9,573 at LOD0 | helmet | 5 |
  | brows | 2,570 at LOD0 | none | 2 |
  | lashes | none: they are part of the face mesh, with `Eyelashes_Color.png` | | |
  | peachfuzz | nothing built, nothing exported | | |

  Card textures are not colour maps. Hair has a 4096 px `CardsAtlas_Attribute`
  (coverage, depth and strand attributes in channels), a 512 px
  `CardsAtlas_Tangent`, and three maps for the helmet meshes
  (`ColorXYDepthGroupID`, `RootUVSeedCoverage`, `TangentStrandU`). Hair
  colour is computed by Epic's hair material from melanin and redness, so
  step 4 has to unpack the atlas into coverage (alpha) and build base colour
  from the preset. That also means **hair colour stays a material
  parameter**. The card meshes are static, unskinned and already in head
  space; step 4 binds hair to `head` and takes beard and moustache weights
  from the face under them.
- **Body** (`SKM_pilot_male_BodyMesh.fbx`): 341 joints, 4 LODs of 60,816 /
  15,196 / 6,632 / 1,952 triangles, up to 8 influences per vertex (4 at
  LOD3), one material, no morph targets. It ends at the neck.
- **Face** as built by the `OPTIMIZED` pipeline
  (`SKM_pilot_male_FaceMesh.fbx`): 874 joints, 4 LODs of 34,514 / 6,872 /
  1,524 / 356 triangles, 12 material slots (skin per LOD band, teeth, two
  eyes, eye shell, lashes, lacrimal fluid, two hidden), up to 8 influences,
  **no morph targets**: this pipeline drives the face with joints only.
- **Face from `export_geometry`** (`Export/Geometry/pilot_male_Head.fbx`,
  47 MB): the full 8 LODs (64,094 triangles at LOD0, which the optimized
  build drops), the same 874 joints, up to 12 influences and **859 morph
  targets** named like `brow_down_L`. This is the source for the 40 named
  morphs in step 4. `pilot_male_FullBody.fbx` is body and head as one
  95,330-triangle mesh on the 341-joint body skeleton, clay material only.
- **Joint budget.** 341 body joints and 874 face joints against Bevy's 256
  per skin. Step 4 must drop the face joints except `eye_l`, `eye_r` and
  `jaw` (the handoff's list) and the body's corrective and twist helpers.
- **Textures.** Baked by the build: body base colour 4096, normal and
  packed specular/roughness (`SRMF`) 8192, scatter 512; head base colour
  2048, normal and `SRMF` 4096, scatter 512; iris and sclera 2048 per eye;
  teeth 1024 to 2048. The DCC export (`dcc/pilot_male/Maps`) carries the
  unbaked sets, including the three animated colour and wrinkle normal
  sets with their masks, plus `head.dna` and `body.dna`, but only at 2048
  px. There is no metallic-roughness set as such: `SRMF` has to be repacked
  to ORM in step 4.
- **Resolution falls short of the request.** The preset asks the cloud for
  8K sources and the character asset holds them (1.3 GB), yet the largest
  base colour that leaves is 4096 (body) and 2048 (head); only the body
  normal and `SRMF` come out at 8192. `CINEMATIC` quality was tried in
  step 4 and bakes the same sizes, so the project's "8K where available"
  texture rule is not met for the head.
- Grooms are written twice: under `built/` with the build (fitted to this
  head) and under `grooms/<slot>/` from the wardrobe item (the unfitted
  original). 52 MB, left as is for the pilot.

## Limits read from Bevy 0.20.1 (for step 4)

- `bevy_mesh::morph::MAX_MORPH_WEIGHTS` is 256, so the handoff's ceiling of
  40 morph targets is a budget choice, not an engine limit.
- `bevy_pbr::render::skin::MAX_JOINTS` is 256 per skin. The MetaHuman body
  and face rigs together have far more joints, so the reduced skeleton must
  stay under 256.

## What the machine offers for the preset

Wardrobe items found in the optional content: 38 hair styles, 16 beards, 16
moustaches, 18 eyebrows, 6 eyelashes, 1 peach fuzz, and one garment
(`WI_DefaultGarment`). Candidates for "short side-parted dark brown hair,
short beard": `WI_Hair_S_SideSweptFringe` or `WI_Hair_S_Casual`, and
`WI_Beard_S_Full` or `WI_Beard_M_Stubble`. The choice is made by looking at
the first build, and lives in the preset.

## Plan

Layout as the handoff gives it:

```
tools/metahuman/
  ue/               Python run inside Unreal (create, build, export)
  blender/          headless Blender conversion to glTF
  presets/          character definitions as data
  local.ron         machine paths (gitignored); local.example.ron committed
  manifest.ron      what was built, from which preset, engine version
assets/models/character/      converted .glb (LFS)
assets/textures/character/    converted textures (LFS)
assets/source/metahuman/      raw Unreal exports (ignored)
```

1. **Build** (`ue/build_character.py`). Reads `presets/pilot_male.json`
   (JSON, because the editor's Python has no RON reader), creates the
   character, applies body, face, skin, eyes and grooms, requests textures
   and auto-rigging, builds. Every value comes from the preset.
2. **Export** (`ue/export_character.py`). DCC export, DNA files, and project
   geometry and materials; then whatever of the assembled assets (skeletal
   meshes, textures, groom cards and meshes) can be written to disk with the
   editor's own exporters. Reports exactly what hair leaves Unreal.
3. **Convert** (`blender/convert.py`). One `.glb` to the contract in the
   handoff: metres, glTF axes, feet at origin, one documented skeleton,
   at most 40 morph targets, hideable body parts, sockets, 4 influences,
   metallic-roughness materials with external textures, hair cards,
   LOD0 to LOD2.
4. **Review renders**, then the **load test** in the engine.
5. **One command.** A driver script in `tools/metahuman/` reads `local.ron`
   and runs build, export and convert in order.

## The glTF contract (step 4)

`python tools/metahuman/run.py convert` runs `blender/convert.py` headless
(about 35 s) and writes `assets/models/character/<name>/<name>.glb`, the
textures beside it under `assets/textures/character/<name>/`, and
`tools/metahuman/manifest.ron`, which lists the joints, morph targets,
sockets, triangle counts and files of the last conversion. The names live in
`blender/contract.py`; the expressions in `blender/expressions.json`.

- **Space.** Metres, glTF axes (+Y up, the character faces +Z), feet at the
  origin. The pilot's lowest vertex is 1.3 mm below zero (the sole in the
  A-pose); it is not shifted.
- **Skeleton.** One skin of 102 joints, root `pelvis`, MetaHuman names kept:
  spine, neck, head, clavicles, arms with two twist joints per segment, all
  finger joints with metacarpals, legs with twist joints, feet, toes, and
  `eye_l`, `eye_r`, `jaw`. The other 239 body joints (correctives, helpers)
  and 867 face joints are dropped; their weights go to the nearest kept
  ancestor, then the four largest are kept and normalised. Joint axes are
  what Blender's FBX importer and glTF exporter make of Unreal's, not a
  convention of our own: retargeting must go by name and rest pose.
- **Eyes and jaw.** The eyeballs are weighted wholly to `eye_l` / `eye_r`
  (placed on `FACIAL_L_Eye` / `FACIAL_R_Eye`). `jaw` sits on `FACIAL_C_Jaw`
  but carries no weights: the jaw moves with the `jaw_open` morph, because a
  single joint cannot reproduce what the rig does with it (opening the jaw
  moves 667 face joints). It
  is there to attach things to and for a later weighted jaw if wanted.
- **Morph targets.** 40, on the head at every LOD and on beard, moustache
  and brows, in the order of `expressions.json`: blink, squint and wide per
  eye, brows (5), jaw (4), smile, frown and stretch per side, nose wrinkle,
  lips (5), cheek puff, and 12 visemes. Each is a set of MetaHuman rig
  controls. The converter reads `head.dna` with its own reader
  (`blender/dna.py`, standard library only, checked against the FBX rest
  pose to 0.002 mm), evaluates the rig for those controls, skins the head
  with all 874 joints and adds the corrective blend shapes, and stores the
  difference from rest. The 859 morphs in Epic's FBX are only correctives
  (a blink moves 2.5 mm there); the motion is in the joints, so they cannot
  be used directly. Hair on the face gets the displacement of the skin
  under it. Largest reach: `jaw_open` 35 mm, `blink` 17 mm.
- **Parts.** `Head`, `Torso`, `Arms`, `Hands`, `Legs`, `Feet`, each its own
  mesh node per LOD (`Torso_LOD1` and so on; LOD0 has no suffix). The body
  is cut by each face's dominant joint, borders are shared vertex for
  vertex and keep the original normals, so hiding a part leaves a clean
  edge and showing all leaves no visible seam. `Head` is Epic's head mesh
  and meets `Torso` at the neck. Hair parts: `Hair`, `Beard`, `Moustache`,
  `Brows`; lashes are inside `Head`.
- **Sockets.** Empty nodes parented to joints: `socket_head` (head, crown),
  `socket_back` and `socket_chest` (`spine_04`, on the surface),
  `socket_belt` (pelvis, front), `socket_hand_l` / `_r` (palms),
  `socket_thigh_l` / `_r` (outer thigh), found by ray casts against the
  mesh. `BB102_Socket` is placed with `socket_hand_r`: nothing in this
  repository says what it is, so that is a guess for Cody to correct.
- **Materials.** glTF metallic-roughness, nine: `skin_body`, `skin_head`,
  `eye`, `teeth`, `lashes`, `hair`, `beard`, `moustache`, `brows`. Textures
  are external PNG files referenced by relative URI: `_BaseColor`,
  `_Normal` (green flipped to the glTF convention), `_ORM` for skin
  (occlusion 1, roughness from Epic's packed map, metallic 0) and a loose
  `_Scatter` map for body and head that no material references yet. Epic's
  eye shell, lacrimal fluid and two hidden face slots are left out.
- **Hair.** Cards. Coverage comes from Epic's attribute atlas (red), shade
  variation from its root-to-tip and per-strand channels; the colour is the
  material's base colour factor, computed from the preset's melanin and
  redness. Cards are alpha-masked at 0.3 and double-sided. The fitted cards
  are the ones under `built/<name>/Grooms/`; the copies under
  `grooms/<slot>/` are the unfitted originals and only their atlases are
  used. The atlas is the first UV layer.
- **LODs.** Three, chosen in the preset (`convert.lods`): Epic's body LOD
  0 / 1 / 2, head LOD 0 / 3 / 5, groom LOD 0 / 2 / 4. Triangles in all:
  175,557 / 39,168 / 13,466, of which hair, beard, moustache and brows are
  53,593 / 17,566 / 5,390.
- **Size.** The `.glb` is 75 MB (most of it morph data: 40 targets on
  61,000 head triangles and on three hair meshes, three LODs). The 17
  textures are 245 MB as PNG.

Not to the project's rules yet, and why:

- **PNG, not KTX2.** The texture rule asks for KTX2 with mips and quality
  tiers. The pilot ships PNG so Blender and the engine read the same files;
  the engine therefore loads them uncompressed and without mips. The
  compression step belongs with the tier work once Cody approves the route.
- **Resolution.** `CINEMATIC` build quality was tried and gives the same
  sizes as `HIGH`: head base colour 2048, head normal 4096, body base
  colour 4096, body normal 8192. The 8K sources are in the character asset
  but the bake does not use them at full size. The unbaked DCC maps are
  2048. So "8K where available" is met only for the body normal and
  roughness.
- **Peach fuzz** is not built by Unreal and is absent.

## Where the handoff and the repository differ

- The handoff refers to a contract "the MakeHuman pilot established" and to
  "existing pack scenes" that use `BB102_Socket`. Nothing of that pilot is in
  this repository (no handoff, no note, no socket name in any file), so the
  contract is taken from the handoff's own list.
- Handoff 08b is paused after its step 1 (see 0018), so this runs after that
  point, not after a finished 08b.

## Questions the pilot must answer

Filled in as the steps are built.

- One command, no manual clicks apart from sign-in?
- What hair leaves Unreal, and how good are the cards?
- Do all heads share one topology?
- How are skin tone, eye colour and hair colour represented?
- What is lost without Epic's shaders, and what does stage 14 need?
- Clothing: what exports, and does project-made clothing fit?

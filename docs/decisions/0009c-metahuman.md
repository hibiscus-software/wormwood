# 0009c — MetaHuman pipeline pilot

Handoff 09c. Written before the code; each section is corrected as its step
is built. The number follows the handoff, not the sequence of this folder
(`0009` is the clouds note).

Status: **step 1 (plan) done.** Steps 2 to 6 not started.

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
4. **Epic sign-in.** Not tested yet; the first cloud call in step 2 will show
   it. The docs say the first auto-rigging request in a session starts the
   sign-in flow, and do not say how that behaves with nobody present.
5. **Headless.** With the editor closed,
   `UnrealEditor-Cmd.exe <project> -run=pythonscript -script="<file> <args>"`
   runs a script in 9 to 22 s and returns its exit code. Paths must use
   forward slashes: the commandlet reads `\052` in a Windows path as an
   escape. Running inside an open editor has not been needed.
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

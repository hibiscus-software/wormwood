# /*
#  * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
#  * licensed under the terms of the MIT license which can be found in the
#  * root directory of this project.
#  */
"""Pure-Python reader and evaluator for MetaHuman `.dna` binary rig files.

Standard library only, so it runs inside Blender's Python. The format and the
evaluation rules were taken from the RigLogic sources shipped with Unreal
Engine 5.8 (paths below are relative to `Engine/`, and all of them start with
`Plugins/Animation/RigLogic/Source/`, shortened here to `RL/`):

  * layout of every section: `RL/RigLogicLib/Private/dna/DNA.h`
  * binary archive rules:    `RL/RigLogicLib/Public/terse/archives/binary/InputArchive.h`
  * evaluation:              `RL/RigLogicLib/Private/riglogic/`

What is read
------------
Header, layer index, and the layers `desc`, `defn`, `bhvr`, `rbfb`, `rbfe`,
`jbmd`, `twsw`, `dsce`, plus the control names of `mlbh` and the emptiness of
`mlbe`. Geometry (`geom`) is read only when asked for (`read(path,
geometry=True)`): points, texture coordinates and faces of every mesh, not
its skin weights or blend shape targets. Any unknown layer is skipped through
the offsets in the layer index. File generation 2 only (2.2 and later use the layer index;
the 2.1 section table is read too, but no 2.1 file was available to test).

Units and conventions
---------------------
  * `Dna.translation_unit` is "cm" or "m", `Dna.rotation_unit` is "degrees" or
    "radians", `Dna.coordinate_system` gives the direction of +X, +Y, +Z.
    MetaHuman files are cm, degrees, (left, up, front): the Maya source
    system. Unreal converts the data to (left, down, front) when it loads a
    DNA, so numbers seen inside the engine differ from the ones here.
  * `neutral_translations` / `neutral_rotations` are local (parent-relative).
    A rotation triple (rx, ry, rz) is an Euler rotation in `rotation_sequence`
    ("xyz" unless a `dsce` layer says otherwise). For "xyz" the X rotation is
    applied first: R = Rz * Ry * Rx on column vectors, the same as Blender's
    'XYZ' Euler mode and Maya's xyz rotate order. `rotation_sign` multiplies
    each angle (always +1 in the files seen).
  * `Pose.joint_deltas[joint] = (tx, ty, tz, rx, ry, rz, sx, sy, sz)`:
      - translation = neutral translation + (tx, ty, tz)
      - rotation    = R(neutral) * R(delta): the delta is its own Euler
        rotation in the same sequence, applied before the neutral rotation
        (in Maya terms neutral is jointOrient and the delta is `rotate`).
        The angles are NOT added to the neutral Euler angles. Unreal does
        `FQuat(Neutral) * FQuat(Delta)` in
        `RL/RigLogicModule/Private/RigUnit_RigLogic.cpp`.
      - scale       = 1 + (sx, sy, sz)
    `euler_to_quat` converts either triple to an (x, y, z, w) quaternion.
  * `joint_parents[i]` is the parent index as stored; the root is its own
    parent.

What `evaluate` does
--------------------
Same order as `RigLogicImpl::calculate`: RBF solvers, PSD (corrective)
controls, joints, blend shape channels.

Implemented:
  * raw controls (unclamped, quaternion `.qw` inputs default to 1 as in
    `riglogic/controls/ControlsFactory.cpp`)
  * RBF pose controls (additive and interpolative solvers, all distance and
    kernel functions; computed in double precision, Unreal uses float)
  * PSD controls (product of clamped inputs times the row weight, capped at 1)
  * joint groups whose rotations are stored as Euler angles
  * blend shape channel weights
  * GUI to raw control mapping (`map_gui_to_raw`)

Not implemented; `evaluate` raises `NotImplementedError` (or warns and leaves
those outputs at zero with `strict=False`) when the file uses them:
  * joints whose rotation representation is Quaternion (`jbmd` layer)
  * twist and swing setups (`twsw` layer)
  * machine-learned behaviour (`mlbh` / `mlbe` layers)
Animated maps (wrinkle map masks) are listed by name but not evaluated.
"""

import array
import math
import struct
import sys
import warnings

__all__ = ["Dna", "Pose", "read", "euler_to_quat"]

_TRANSLATION_UNITS = ("cm", "m")  # dna/Configuration.h, TranslationUnit
_ROTATION_UNITS = ("degrees", "radians")  # dna/Configuration.h, RotationUnit
_DIRECTIONS = ("left", "right", "up", "down", "front", "back")  # tdm/Types.h, axis_dir
_ROTATION_SEQUENCES = ("xyz", "xzy", "yxz", "yzx", "zxy", "zyx")  # tdm/Types.h, rot_seq
_ARCHETYPES = ("asian", "black", "caucasian", "hispanic", "alien", "other")
_GENDERS = ("male", "female", "other")

# dna/layers/RBFBehavior.h
_SOLVER_ADDITIVE, _SOLVER_INTERPOLATIVE = 0, 1
_DIST_EUCLIDEAN, _DIST_QUATERNION, _DIST_SWING, _DIST_TWIST = 0, 1, 2, 3
_FN_GAUSSIAN, _FN_EXPONENTIAL, _FN_LINEAR, _FN_CUBIC, _FN_QUINTIC = 0, 1, 2, 3, 4
_NORMALIZE_ALWAYS = 1
_AUTOMATIC_RADIUS_ON = 0

_ROTATION_QUATERNION = 1  # dna/layers/JointBehaviorMetadata.h, RotationRepresentation


def _enum(names, value):
    return names[value] if 0 <= value < len(names) else "unknown(%d)" % value


class _Stream:
    """Cursor over the file bytes.

    Rules from terse/archives/binary/InputArchive.h as instantiated in
    dna/stream/FilteredBinaryInputArchive.h: every integer and float is
    big-endian ("network" order); a vector or string is a u32 element count
    followed by the elements; structs are their fields in order, no padding.
    """

    def __init__(self, data):
        self.data = data
        self.pos = 0

    def u8(self):
        value = self.data[self.pos]
        self.pos += 1
        return value

    def u16(self):
        value = struct.unpack_from(">H", self.data, self.pos)[0]
        self.pos += 2
        return value

    def u32(self):
        value = struct.unpack_from(">I", self.data, self.pos)[0]
        self.pos += 4
        return value

    def f32(self):
        value = struct.unpack_from(">f", self.data, self.pos)[0]
        self.pos += 4
        return value

    def count(self, item_size=1):
        n = self.u32()
        if n * item_size > len(self.data) - self.pos:
            raise ValueError("corrupt DNA: element count %d at offset %d runs past the end" % (n, self.pos - 4))
        return n

    def numbers(self, code):
        """A vector of u16 ('H'), u32 ('I') or float ('f') as an array."""
        values = array.array(code)
        n = self.count(values.itemsize)
        end = self.pos + n * values.itemsize
        values.frombytes(self.data[self.pos:end])
        self.pos = end
        if sys.byteorder == "little":
            values.byteswap()
        return values

    def string(self):
        n = self.count()
        text = self.data[self.pos:self.pos + n].decode("utf-8", "replace")
        self.pos += n
        return text

    def vector(self, read_item):
        return [read_item() for _ in range(self.count())]

    def strings(self):
        return self.vector(self.string)

    def lod_mapping(self):
        """RawLODMapping: `lods[lod]` selects one of the index lists."""
        lods = self.numbers("H")
        indices = self.vector(lambda: self.numbers("H"))
        return [list(indices[i]) if i < len(indices) else [] for i in lods]

    def vector3s(self):
        """RawVector3Vector: all xs, then all ys, then all zs."""
        xs, ys, zs = self.numbers("f"), self.numbers("f"), self.numbers("f")
        return list(zip(xs, ys, zs))


class _ConditionalTable:
    """RawConditionalTable: piecewise-linear input -> output rows."""

    def __init__(self, stream=None):
        codes = "HHffff"
        fields = [stream.numbers(c) if stream else array.array(c) for c in codes]
        (self.input_indices, self.output_indices, self.from_values,
         self.to_values, self.slope_values, self.cut_values) = fields


class _JointGroup:
    """RawJointGroup: a dense rows x columns matrix, stored row by row.

    Row r drives joint attribute `output_indices[r]` (joint * 9 + attribute,
    attributes being tx ty tz rx ry rz sx sy sz) and column c is weighted by
    control `input_indices[c]`. `lods[lod]` is how many leading rows that LOD
    evaluates.
    """

    def __init__(self, stream):
        self.lods = stream.numbers("H")
        self.input_indices = stream.numbers("H")
        self.output_indices = stream.numbers("H")
        self.values = stream.numbers("f")
        self.joint_indices = stream.numbers("H")


class _RbfSolver:
    """RawRBFSolver plus the values RigLogic derives from it when it loads."""

    def __init__(self, stream):
        size = stream.u32()  # byte size of the rest of this solver
        end = stream.pos + size
        self.name = stream.string()
        self.raw_control_indices = list(stream.numbers("H"))
        self.pose_indices = list(stream.numbers("H"))
        self.raw_control_values = list(stream.numbers("f"))
        self.radius = stream.f32()
        self.weight_threshold = stream.f32()
        self.solver_type = stream.u16()
        self.automatic_radius = stream.u16()
        self.distance_method = stream.u16()
        self.normalize_method = stream.u16()
        self.function_type = stream.u16()
        self.twist_axis = stream.u16()
        stream.pos = end
        self.prepared = None  # (targets, radius, inverse coefficients), built on first use


class Pose:
    """Result of `Dna.evaluate`.

    joint_deltas: joint index -> (tx, ty, tz, rx, ry, rz, sx, sy, sz), deltas
        against neutral in the file's units, only for joints that move.
    blend_shapes: blend shape channel name -> weight, non-zero only.
    psds: PSD row index (0-based, see `Dna.psd_names`) -> value, non-zero only.
    rbf_poses: RBF pose control name -> value, non-zero only.
    """

    def __init__(self, joint_deltas, blend_shapes, psds, rbf_poses):
        self.joint_deltas = joint_deltas
        self.blend_shapes = blend_shapes
        self.psds = psds
        self.rbf_poses = rbf_poses


class Dna:
    """Contents of one `.dna` file. See the module docstring for conventions."""

    def __init__(self):
        self.generation = 0
        self.version = 0
        self.layers = []  # (id, "major.minor", offset, size) for every layer in the file

        # desc
        self.name = ""
        self.archetype = ""
        self.gender = ""
        self.age = 0
        self.metadata = {}
        self.translation_unit = "cm"
        self.rotation_unit = "degrees"
        self.coordinate_system = ("left", "up", "front")
        self.lod_count = 0
        self.max_lod = 0
        self.complexity = ""
        self.db_name = ""
        # dsce (defaults are the ones RawDescriptorExt starts with)
        self.rotation_sequence = "xyz"
        self.rotation_sign = (1, 1, 1)
        self.face_winding_order = "ccw"

        # defn
        self.gui_control_names = []
        self.raw_control_names = []
        self.joint_names = []
        self.blend_shape_names = []
        self.animated_map_names = []
        self.mesh_names = []
        self.meshes = []  # filled by read(..., geometry=True)
        self.joint_parents = []
        self.neutral_translations = []
        self.neutral_rotations = []
        self.lod_joint_indices = []  # per LOD: joints present in that LOD
        self.lod_blend_shape_indices = []
        self.lod_animated_map_indices = []
        self.lod_mesh_indices = []
        self.mesh_blend_shape_channels = []  # (mesh index, blend shape channel index)

        # bhvr
        self.psd_count = 0
        self.psd_inputs = []  # per PSD row: (weight, [control indices])
        self.psd_names = []  # per PSD row: input control names joined with " * "
        self.joint_row_count = 0
        self.joint_column_count = 0
        self._gui_to_raw = _ConditionalTable()
        self._psd_matrix = ((), (), ())  # sparse rows, columns, values
        self._joint_groups = []
        self._blend_shape_lods = []
        self._blend_shape_inputs = []
        self._blend_shape_outputs = []
        self._animated_map_lods = []
        self._animated_maps = _ConditionalTable()

        # rbfb / rbfe
        self.rbf_solver_names = []
        self.rbf_pose_names = []
        self.rbf_pose_control_names = []
        self._rbf_solvers = []
        self._rbf_lod_solvers = []
        self._rbf_pose_scales = []
        self._rbf_poses_ext = []  # per pose: (input controls, output controls, output weights)

        # jbmd / twsw / mlbh / mlbe
        self.joint_rotation_is_quaternion = []
        self.twist_count = 0
        self.swing_count = 0
        self.ml_control_names = []
        self._quaternion_inputs = []  # raw controls from twist/swing setups
        self._has_ml_operations = False

    # -- derived sizes ------------------------------------------------------

    @property
    def control_count(self):
        """Raw, PSD, ML and RBF pose controls share one index space, in that order."""
        return (len(self.raw_control_names) + self.psd_count
                + len(self.ml_control_names) + len(self.rbf_pose_control_names))

    def control_name(self, index):
        """Name of any control index used by joints, PSDs or blend shapes."""
        raw = len(self.raw_control_names)
        if index < raw:
            return self.raw_control_names[index]
        index -= raw
        if index < self.psd_count:
            return "psd[%d]" % index
        index -= self.psd_count
        if index < len(self.ml_control_names):
            return self.ml_control_names[index]
        index -= len(self.ml_control_names)
        if index < len(self.rbf_pose_control_names):
            return self.rbf_pose_control_names[index]
        return "control[%d]" % (index + self.control_count - len(self.rbf_pose_control_names))

    def unsupported_features(self):
        """Behaviour present in the file that `evaluate` cannot compute."""
        found = []
        quaternion = set()
        for group in self._joint_groups:
            for attribute in group.output_indices:
                joint = attribute // 9
                if 3 <= attribute % 9 < 6 and self._is_quaternion(joint):
                    quaternion.add(joint)
        if quaternion:
            found.append("%d joints with quaternion rotation behaviour" % len(quaternion))
        if self.twist_count or self.swing_count:
            found.append("%d twist and %d swing setups" % (self.twist_count, self.swing_count))
        if self.ml_control_names or self._has_ml_operations:
            found.append("machine-learned behaviour")
        return found

    def _is_quaternion(self, joint):
        flags = self.joint_rotation_is_quaternion
        return joint < len(flags) and flags[joint]

    # -- evaluation ---------------------------------------------------------

    def map_gui_to_raw(self, gui_weights):
        """GUI control values (name -> value) to raw control weights.

        Mirrors ConditionalTable::calculateForward in
        riglogic/conditionaltable/ConditionalTable.cpp; outputs are clamped
        to 0..1 and only non-zero ones are returned.
        """
        lookup = {name: i for i, name in enumerate(self.gui_control_names)}
        inputs = [0.0] * len(self.gui_control_names)
        for name, value in gui_weights.items():
            inputs[lookup[name]] = float(value)
        outputs = _conditional_forward(self._gui_to_raw, inputs, len(self.raw_control_names))
        return {self.raw_control_names[i]: v for i, v in enumerate(outputs) if v != 0.0}

    def evaluate(self, weights, lod=0, strict=True):
        """Evaluate the rig for raw control weights (name -> value, 0..1).

        Controls not named are 0, except quaternion `.qw` inputs of RBF, twist
        and swing setups, which default to 1 (identity rotation). Returns a
        `Pose`. Raises `NotImplementedError` if the file relies on behaviour
        this module does not compute; with `strict=False` it warns instead and
        leaves those outputs at zero.
        """
        if not 0 <= lod < self.lod_count:
            raise ValueError("lod %d out of range, the file has %d" % (lod, self.lod_count))
        unsupported = self.unsupported_features()
        if unsupported:
            message = "DNA uses behaviour that is not implemented: " + "; ".join(unsupported)
            if strict:
                raise NotImplementedError(message)
            warnings.warn(message + " (those outputs are left at zero)", stacklevel=2)

        raw_count = len(self.raw_control_names)
        controls = [0.0] * self.control_count

        # riglogic/controls/ControlsFactory.cpp, createInitialControlValues:
        # quaternion w components start at 1.
        for index in self._initial_quaternion_controls():
            controls[index] = 1.0
        lookup = self._raw_lookup()
        for name, value in weights.items():
            if name not in lookup:
                raise KeyError("unknown raw control %r" % (name,))
            controls[lookup[name]] = float(value)

        self._evaluate_rbf(controls, lod)
        self._evaluate_psds(controls)
        deltas = self._evaluate_joints(controls, lod)
        shapes = self._evaluate_blend_shapes(controls, lod)

        psds = {i: controls[raw_count + i] for i in range(self.psd_count) if controls[raw_count + i] != 0.0}
        rbf_base = raw_count + self.psd_count + len(self.ml_control_names)
        rbf = {name: controls[rbf_base + i]
               for i, name in enumerate(self.rbf_pose_control_names) if controls[rbf_base + i] != 0.0}
        return Pose(deltas, shapes, psds, rbf)

    def _raw_lookup(self):
        lookup = getattr(self, "_raw_lookup_cache", None)
        if lookup is None:
            lookup = {name: i for i, name in enumerate(self.raw_control_names)}
            self._raw_lookup_cache = lookup
        return lookup

    def _initial_quaternion_controls(self):
        indices = []
        sources = [solver.raw_control_indices for solver in self._rbf_solvers] + [self._quaternion_inputs]
        for source in sources:
            for index in source:
                if index < len(self.raw_control_names) and self.raw_control_names[index].endswith((".w", ".qw")):
                    indices.append(index)
        return indices

    def _evaluate_rbf(self, controls, lod):
        # riglogic/rbf/cpu/CPURBFBehaviorEvaluator.h
        if lod >= len(self._rbf_lod_solvers):
            return
        for solver_index in self._rbf_lod_solvers[lod]:
            solver = self._rbf_solvers[solver_index]
            for pose in solver.pose_indices:
                for output in self._rbf_poses_ext[pose][1]:
                    controls[output] = 0.0
            inputs = [controls[i] for i in solver.raw_control_indices]
            pose_weights = self._solve_rbf(solver, inputs)
            for local, pose in enumerate(solver.pose_indices):
                pose_inputs, pose_outputs, output_weights = self._rbf_poses_ext[pose]
                input_weight = 1.0
                for index in pose_inputs:
                    input_weight *= controls[index]
                for output, weight in zip(pose_outputs, output_weights):
                    controls[output] += weight * pose_weights[local] * input_weight

    def _prepare_rbf(self, solver):
        # riglogic/rbf/cpu/RBFSolver.cpp (constructor) and CPURBFBehaviorFactory.h
        width = len(solver.raw_control_indices)
        values = solver.raw_control_values
        targets = [_rbf_convert(solver, values[i:i + width]) for i in range(0, len(values), width)]
        count = len(targets)
        # The radius is an angle in the file's rotation unit; RigLogic works in radians.
        radius = math.radians(solver.radius) if self.rotation_unit == "degrees" else solver.radius
        if solver.automatic_radius == _AUTOMATIC_RADIUS_ON and count > 1:
            total = sum(_rbf_distance(solver, targets[i], targets[j])
                        for i in range(count) for j in range(i + 1, count))
            radius = total / (count * (count - 1) / 2.0)
        inverse = None
        if solver.solver_type == _SOLVER_INTERPOLATIVE:
            # riglogic/rbf/cpu/InterpolativeRBFSolver.cpp, buildCoefficients
            kernel = [[_rbf_kernel(solver, _rbf_distance(solver, a, b), radius) for b in targets] for a in targets]
            inverse = _invert(kernel)
        solver.prepared = (targets, radius, inverse)

    def _solve_rbf(self, solver, inputs):
        if solver.prepared is None:
            self._prepare_rbf(solver)
        targets, radius, inverse = solver.prepared
        inputs = _rbf_convert(solver, inputs)
        weights = [_rbf_kernel(solver, _rbf_distance(solver, target, inputs), radius) for target in targets]
        if inverse is not None:
            weights = [min(1.0, max(0.0, sum(c * w for c, w in zip(row, weights)))) for row in inverse]
        # RBFSolver::normalizeAndCutOff
        total = sum(weights)
        ratio = 1.0
        if total > 1.0 or (solver.normalize_method == _NORMALIZE_ALWAYS and total != 0.0):
            ratio = 1.0 / total
        result = []
        for local, weight in enumerate(weights):
            weight *= ratio * self._rbf_pose_scales[solver.pose_indices[local]]
            result.append(weight if weight > solver.weight_threshold else 0.0)
        return result

    def _evaluate_psds(self, controls):
        # riglogic/psdnet/PSDNetImpl.cpp: inputs are clamped to 0..1 and read
        # before any PSD output is written; the output is capped at 1 only.
        raw_count = len(self.raw_control_names)
        clamped = [min(1.0, max(0.0, v)) for v in controls]
        for row, (weight, inputs) in enumerate(self.psd_inputs):
            value = weight
            for index in inputs:
                value *= clamped[index]
                if value == 0.0:
                    break
            controls[raw_count + row] = min(1.0, value) if inputs else 0.0

    def _evaluate_joints(self, controls, lod):
        # riglogic/joints/cpu/bpcm/BPCMCalculationStrategy.h: each group is a
        # plain matrix * vector product, written (not added) to its outputs.
        outputs = [0.0] * (len(self.joint_names) * 9)
        for group in self._joint_groups:
            rows = group.lods[lod] if lod < len(group.lods) else 0
            columns = len(group.input_indices)
            active = [(c, controls[i]) for c, i in enumerate(group.input_indices) if controls[i] != 0.0]
            values = group.values
            for row in range(rows):
                attribute = group.output_indices[row]
                if 3 <= attribute % 9 < 6 and self._is_quaternion(attribute // 9):
                    continue  # quaternion rows belong to an evaluator that is not implemented
                base = row * columns
                outputs[attribute] = sum(values[base + c] * v for c, v in active)
        deltas = {}
        for joint in range(len(self.joint_names)):
            delta = tuple(outputs[joint * 9:joint * 9 + 9])
            if any(delta):
                deltas[joint] = delta
        return deltas

    def _evaluate_blend_shapes(self, controls, lod):
        # riglogic/blendshapes/BlendShapesImpl.cpp: a straight copy of control values.
        count = self._blend_shape_lods[lod] if lod < len(self._blend_shape_lods) else 0
        shapes = {}
        for i in range(count):
            value = controls[self._blend_shape_inputs[i]]
            if value != 0.0:
                shapes[self.blend_shape_names[self._blend_shape_outputs[i]]] = value
        return shapes

    # -- summary ------------------------------------------------------------

    def summary(self, names=5):
        """Human-readable overview, used by the command line check."""
        def head(items):
            more = ", ..." if len(items) > names else ""
            return "%d [%s%s]" % (len(items), ", ".join(items[:names]), more)

        lines = [
            "format:             generation %d, version %d" % (self.generation, self.version),
            "layers:             " + ", ".join("%s %s" % (i, v) for i, v, _, _ in self.layers),
            "name:               %r (archetype %s, gender %s, age %d)" % (
                self.name, self.archetype, self.gender, self.age),
            "metadata:           %r" % (self.metadata,),
            "db / complexity:    %s / %s" % (self.db_name, self.complexity),
            "units:              %s, %s" % (self.translation_unit, self.rotation_unit),
            "axes (+X, +Y, +Z):  %s" % ", ".join(self.coordinate_system),
            "rotation:           sequence %s, sign %r, winding %s" % (
                self.rotation_sequence, self.rotation_sign, self.face_winding_order),
            "LODs:               %d (max LOD %d)" % (self.lod_count, self.max_lod),
            "joints:             " + head(self.joint_names),
            "joints per LOD:     %r" % ([len(x) for x in self.lod_joint_indices],),
            "raw controls:       " + head(self.raw_control_names),
            "gui controls:       " + head(self.gui_control_names),
            "PSD rows:           " + head(self.psd_names),
            "blend shapes:       " + head(self.blend_shape_names),
            "animated maps:      " + head(self.animated_map_names),
            "meshes:             " + head(self.mesh_names),
            "joint groups:       %d (%d rows x %d columns declared)" % (
                len(self._joint_groups), self.joint_row_count, self.joint_column_count),
            "RBF solvers:        " + head(self.rbf_solver_names),
            "RBF pose controls:  " + head(self.rbf_pose_control_names),
            "quaternion joints:  %d" % sum(self.joint_rotation_is_quaternion),
            "twists / swings:    %d / %d" % (self.twist_count, self.swing_count),
            "ML controls:        %d" % len(self.ml_control_names),
            "not evaluated:      " + ("; ".join(self.unsupported_features()) or "nothing, evaluate() is complete"),
        ]
        return "\n".join(lines)


# -- reading -----------------------------------------------------------------

def read(path, geometry=False):
    """Read a `.dna` file and return a `Dna`.

    With `geometry`, `Dna.meshes` holds the meshes of the file (see `Mesh`).
    """
    with open(path, "rb") as handle:
        data = handle.read()
    stream = _Stream(data)
    dna = Dna()

    # DNA::serialize in dna/DNA.h: 3-byte signature, u16 generation, u16 version.
    if data[:3] != b"DNA":
        raise ValueError("not a DNA file (signature %r)" % (data[:3],))
    stream.pos = 3
    dna.generation = stream.u16()
    dna.version = stream.u16()
    if dna.generation != 2:
        raise ValueError("unsupported DNA generation %d.%d" % (dna.generation, dna.version))

    if dna.version == 1:
        # 2.1 has a fixed table of absolute section offsets instead of layers.
        names = ("desc", "defn", "bhvr", "ctrl", "jnts", "bsch", "anim", "geom")
        offsets = [stream.u32() for _ in names]
        layers = {name: (offset, None) for name, offset in zip(names, offsets)}
        dna.layers = [(name, "1.0", offset, 0) for name, offset in zip(names, offsets)]
    else:
        # 2.2+: a vector of Index {u32 id, u32 version, u32 offset, u32 size}.
        # The id is four ASCII characters, the version is major << 16 | minor,
        # the offset is absolute. Layers this module does not know are simply
        # never visited.
        layers = {}
        for _ in range(stream.count(16)):
            name = data[stream.pos:stream.pos + 4].decode("ascii", "replace")
            stream.pos += 4
            version, offset, size = stream.u32(), stream.u32(), stream.u32()
            if offset + size > len(data):
                raise ValueError("corrupt DNA: layer %r runs past the end of the file" % name)
            layers.setdefault(name, (offset, size))
            dna.layers.append((name, "%d.%d" % (version >> 16, version & 0xFFFF), offset, size))

    readers = (
        ("desc", _read_descriptor), ("dsce", _read_descriptor_ext), ("defn", _read_definition),
        ("bhvr", _read_behavior), ("jbmd", _read_joint_metadata), ("twsw", _read_twist_swing),
        ("mlbh", _read_ml), ("mlbe", _read_ml_ext), ("rbfb", _read_rbf), ("rbfe", _read_rbf_ext),
    )
    for name, reader in readers:
        if name in layers:
            stream.pos = layers[name][0]
            reader(stream, dna)
    if geometry and "geom" in layers:
        stream.pos = layers["geom"][0]
        _read_geometry(stream, dna)
    _finish(dna)
    return dna


class Mesh:
    """One mesh of the `geom` layer, as stored.

    A face is a list of layout indices; layout `i` is the pair
    (`layout_positions[i]`, `layout_uvs[i]`) of indices into `positions`
    and `uvs`. Positions are in the file's unit and axes.
    """

    def __init__(self, name):
        self.name = name
        self.positions = []  # (x, y, z)
        self.uvs = []  # (u, v)
        self.layout_positions = array.array("I")
        self.layout_uvs = array.array("I")
        self.faces = []  # per face: array of layout indices


def _read_geometry(stream, dna):
    # RawGeometry and RawMesh::serialize (the 2.2+ form) in dna/DNA.h: each
    # mesh starts with its size in bytes, counted from just after that
    # number, which is what lets the rest of a mesh be skipped.
    dna.meshes = []
    for index in range(stream.count()):
        size = stream.u32()
        end = stream.pos + size
        name = dna.mesh_names[index] if index < len(dna.mesh_names) else "mesh%d" % index
        mesh = Mesh(name)
        mesh.positions = stream.vector3s()
        us, vs = stream.numbers("f"), stream.numbers("f")
        mesh.uvs = list(zip(us, vs))
        stream.vector3s()  # normals
        mesh.layout_positions = stream.numbers("I")
        mesh.layout_uvs = stream.numbers("I")
        stream.numbers("I")  # layout normals
        mesh.faces = stream.vector(lambda: stream.numbers("I"))
        # Skin weights and blend shape targets are not needed here.
        if stream.pos > end:
            raise ValueError("corrupt DNA: mesh %r is larger than its stated size" % name)
        stream.pos = end
        dna.meshes.append(mesh)


def _read_descriptor(stream, dna):
    # RawDescriptor
    dna.name = stream.string()
    dna.archetype = _enum(_ARCHETYPES, stream.u16())
    dna.gender = _enum(_GENDERS, stream.u16())
    dna.age = stream.u16()
    dna.metadata = dict(stream.vector(lambda: (stream.string(), stream.string())))
    dna.translation_unit = _enum(_TRANSLATION_UNITS, stream.u16())
    dna.rotation_unit = _enum(_ROTATION_UNITS, stream.u16())
    dna.coordinate_system = tuple(_enum(_DIRECTIONS, stream.u16()) for _ in range(3))
    dna.lod_count = stream.u16()
    dna.max_lod = stream.u16()
    dna.complexity = stream.string()
    dna.db_name = stream.string()


def _read_descriptor_ext(stream, dna):
    # RawDescriptorExt: u32 sequence, three u32 signs (stored as +1 / -1 cast
    # to unsigned), and from file version 2.8 a u8 winding order.
    dna.rotation_sequence = _enum(_ROTATION_SEQUENCES, stream.u32())
    dna.rotation_sign = tuple(-1 if stream.u32() == 0xFFFFFFFF else 1 for _ in range(3))
    if dna.version >= 8:
        dna.face_winding_order = "cw" if stream.u8() == 1 else "ccw"


def _read_definition(stream, dna):
    # RawDefinition
    dna.lod_joint_indices = stream.lod_mapping()
    dna.lod_blend_shape_indices = stream.lod_mapping()
    dna.lod_animated_map_indices = stream.lod_mapping()
    dna.lod_mesh_indices = stream.lod_mapping()
    dna.gui_control_names = stream.strings()
    dna.raw_control_names = stream.strings()
    dna.joint_names = stream.strings()
    dna.blend_shape_names = stream.strings()
    dna.animated_map_names = stream.strings()
    dna.mesh_names = stream.strings()
    mesh_indices, channel_indices = stream.numbers("H"), stream.numbers("H")
    dna.mesh_blend_shape_channels = list(zip(mesh_indices, channel_indices))
    dna.joint_parents = list(stream.numbers("H"))
    dna.neutral_translations = stream.vector3s()
    dna.neutral_rotations = stream.vector3s()


def _read_behavior(stream, dna):
    # RawBehavior: controls, joints, blend shape channels, animated maps.
    dna.psd_count = stream.u16()
    dna._gui_to_raw = _ConditionalTable(stream)
    psd_rows, psd_columns, psd_values = stream.numbers("H"), stream.numbers("H"), stream.numbers("f")
    dna._psd_matrix = (psd_rows, psd_columns, psd_values)
    dna.joint_row_count = stream.u16()
    dna.joint_column_count = stream.u16()
    dna._joint_groups = stream.vector(lambda: _JointGroup(stream))
    dna._blend_shape_lods = stream.numbers("H")
    dna._blend_shape_inputs = stream.numbers("H")
    dna._blend_shape_outputs = stream.numbers("H")
    dna._animated_map_lods = stream.numbers("H")
    dna._animated_maps = _ConditionalTable(stream)


def _read_joint_metadata(stream, dna):
    # RawJointBehaviorMetadata: per joint u16 translation, rotation, scale representation.
    flags = []
    for _ in range(stream.count(6)):
        stream.u16()
        flags.append(stream.u16() == _ROTATION_QUATERNION)
        stream.u16()
    dna.joint_rotation_is_quaternion = flags


def _read_twist_swing(stream, dna):
    # RawTwistSwingBehavior: twists then swings, each {weights, output joints,
    # input controls, u16 twist axis}. Only the input controls are kept, for
    # their identity-quaternion defaults.
    def setup():
        stream.numbers("f")
        stream.numbers("H")
        inputs = stream.numbers("H")
        stream.u16()
        return inputs

    twists = stream.vector(setup)
    swings = stream.vector(setup)
    dna.twist_count, dna.swing_count = len(twists), len(swings)
    dna._quaternion_inputs = [i for inputs in twists + swings for i in inputs]


def _read_ml(stream, dna):
    # RawMachineLearnedBehavior starts with the ML control names.
    dna.ml_control_names = stream.strings()


def _read_ml_ext(stream, dna):
    # RawMachineLearnedBehaviorExt starts with a vector of per-type data.
    dna._has_ml_operations = stream.u32() != 0


def _read_rbf(stream, dna):
    # RawRBFBehavior
    dna._rbf_lod_solvers = stream.lod_mapping()
    dna._rbf_solvers = stream.vector(lambda: _RbfSolver(stream))
    poses = stream.vector(lambda: (stream.string(), stream.f32()))
    dna.rbf_solver_names = [solver.name for solver in dna._rbf_solvers]
    dna.rbf_pose_names = [name for name, _ in poses]
    dna._rbf_pose_scales = [scale for _, scale in poses]


def _read_rbf_ext(stream, dna):
    # RawRBFBehaviorExt: pose control names, then per pose which controls gate
    # it and which pose controls it feeds, with weights.
    dna.rbf_pose_control_names = stream.strings()
    dna._rbf_poses_ext = stream.vector(
        lambda: (list(stream.numbers("H")), list(stream.numbers("H")), list(stream.numbers("f"))))


def _finish(dna):
    raw_count = len(dna.raw_control_names)

    # DNA::postLoadActions: files without the `rbfe` layer drive one pose
    # control per pose, named after the pose.
    if not dna._rbf_poses_ext and dna.rbf_pose_names:
        base = raw_count + dna.psd_count + len(dna.ml_control_names)
        dna.rbf_pose_control_names = list(dna.rbf_pose_names)
        dna._rbf_poses_ext = [([], [base + i], [1.0]) for i in range(len(dna.rbf_pose_names))]

    # riglogic/psdnet/PSDNetFactory.cpp: the sparse matrix has one entry per
    # (PSD row, input control); a row's weight is the product of its entries
    # and its value is that weight times the product of its inputs.
    rows, columns, values = dna._psd_matrix
    psds = [[1.0, []] for _ in range(dna.psd_count)]
    for row, column, value in zip(rows, columns, values):
        entry = psds[row - raw_count]
        entry[0] *= value
        entry[1].append(column)
    dna.psd_inputs = [(weight, inputs) for weight, inputs in psds]
    dna.psd_names = []
    for weight, inputs in dna.psd_inputs:
        name = " * ".join(dna.control_name(i).split(".", 1)[-1] for i in inputs)
        dna.psd_names.append(name if weight == 1.0 else "%g * %s" % (weight, name))


# -- helpers -----------------------------------------------------------------

def _conditional_forward(table, inputs, output_count):
    # riglogic/conditionaltable/ConditionalTable.cpp. RigLogic swaps from/to
    # when they are stored in descending order (controls/ControlsFactory.cpp),
    # and after a matching row skips the remaining rows of the same
    # (input, output) pair.
    outputs = [0.0] * output_count
    ins, outs = table.input_indices, table.output_indices
    row, count = 0, len(ins)
    while row < count:
        value = inputs[ins[row]]
        low, high = sorted((table.from_values[row], table.to_values[row]))
        if low <= value <= high:
            outputs[outs[row]] += table.slope_values[row] * value + table.cut_values[row]
            pair = (ins[row], outs[row])
            while row + 1 < count and (ins[row + 1], outs[row + 1]) == pair:
                row += 1
        row += 1
    return [min(1.0, max(0.0, v)) for v in outputs]


def _rbf_convert(solver, values):
    # riglogic/rbf/cpu/RBFSolver.cpp, getInputConvertFun: twist and swing
    # distances first reduce every quaternion to its twist or swing part.
    values = list(values)
    method, axis = solver.distance_method, min(solver.twist_axis, 2)
    if method in (_DIST_EUCLIDEAN, _DIST_QUATERNION):
        return values
    for start in range(0, len(values) - 3, 4):
        x, y, z, w = values[start:start + 4]
        if method == _DIST_TWIST:
            q = [0.0, 0.0, 0.0, w]
            q[axis] = values[start + axis]
            magnitude = math.sqrt(q[axis] * q[axis] + w * w)
            if magnitude == 0.0:
                q = [0.0, 0.0, 0.0, 1.0]
            else:
                q[axis] /= magnitude
                q[3] /= magnitude
        elif axis == 0:
            qw = -math.sqrt(x * x + w * w)
            q = [0.0, (w * y - x * z) / qw, (w * z + x * y) / qw, qw]
        elif axis == 1:
            qw = -math.sqrt(y * y + w * w)
            q = [(w * x + y * z) / qw, 0.0, (w * z - y * x) / qw, qw]
        else:
            qw = -math.sqrt(z * z + w * w)
            q = [(w * x - z * y) / qw, (w * y + z * x) / qw, 0.0, qw]
        values[start:start + 4] = q
    return values


def _twist_angle(q):
    angle = 2.0 * math.atan2(q[0] + q[1] + q[2], q[3])
    if angle > math.pi:
        angle -= 2.0 * math.pi
    elif angle < -math.pi:
        angle += 2.0 * math.pi
    return angle


def _rbf_distance(solver, target, values):
    # riglogic/rbf/cpu/RBFSolver.cpp, DistanceMethodFunctor
    method = solver.distance_method
    if method == _DIST_EUCLIDEAN:
        return math.sqrt(sum((a - b) * (a - b) for a, b in zip(target, values)))
    total = 0.0
    for start in range(0, len(values) - 3, 4):
        a, b = target[start:start + 4], values[start:start + 4]
        if method == _DIST_TWIST:
            difference = _twist_angle(a) - _twist_angle(b)
        else:
            # Arc length between two rotations; q and -q are the same rotation.
            dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
            squared = dot * dot
            difference = 0.0 if squared > 1.0 else math.acos(2.0 * squared - 1.0)
        total += difference * difference
    return math.sqrt(total)


def _rbf_kernel(solver, distance, width):
    # riglogic/rbf/cpu/RBFSolver.cpp, WeightMethodFunctor
    function = solver.function_type
    if function == _FN_GAUSSIAN:
        return math.exp(-distance / (width * width))
    if function == _FN_EXPONENTIAL:
        return math.exp(-2.0 * distance / width)
    power = {_FN_LINEAR: 1, _FN_CUBIC: 3, _FN_QUINTIC: 5}[function]
    return max(0.0, 1.0 - (distance / width) ** power)


def _invert(matrix):
    """Inverse of a small square matrix (Gauss-Jordan, partial pivoting)."""
    size = len(matrix)
    rows = [list(row) + [1.0 if i == j else 0.0 for j in range(size)] for i, row in enumerate(matrix)]
    for column in range(size):
        pivot = max(range(column, size), key=lambda r: abs(rows[r][column]))
        if rows[pivot][column] == 0.0:
            raise ValueError("RBF solver targets are degenerate (singular kernel matrix)")
        rows[column], rows[pivot] = rows[pivot], rows[column]
        scale = 1.0 / rows[column][column]
        rows[column] = [v * scale for v in rows[column]]
        for r in range(size):
            factor = rows[r][column]
            if r != column and factor != 0.0:
                rows[r] = [a - factor * b for a, b in zip(rows[r], rows[column])]
    return [row[size:] for row in rows]


def euler_to_quat(rotation, sequence="xyz", sign=(1, 1, 1), degrees=True):
    """Euler triple (rx, ry, rz) to a quaternion (x, y, z, w).

    Matches tdm's `euler_to_quat` (RL/RigLogicLib/Public/tdm/Quat.h), which
    was checked for "xyz": the first axis of the sequence is applied first.
    Use it for both neutral rotations and rotation deltas, then multiply
    neutral * delta (Hamilton product) to get the posed local rotation.
    """
    result = (0.0, 0.0, 0.0, 1.0)
    for axis in sequence:
        index = "xyz".index(axis)
        angle = rotation[index] * sign[index]
        half = (math.radians(angle) if degrees else angle) * 0.5
        step = [0.0, 0.0, 0.0, math.cos(half)]
        step[index] = math.sin(half)
        result = _quat_multiply(step, result)
    return result


def _quat_multiply(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (aw * bx + ax * bw + ay * bz - az * by,
            aw * by + ay * bw + az * bx - ax * bz,
            aw * bz + az * bw + ax * by - ay * bx,
            aw * bw - ax * bx - ay * by - az * bz)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: dna.py <file.dna>")
    print(read(sys.argv[1]).summary())

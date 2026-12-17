"""Transfer local STEP or IGES roots into shapes and native triangle records."""

from OCP.BRepBuilderAPI import BRepBuilderAPI_Sewing
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.IFSelect import IFSelect_RetDone
from OCP.IGESControl import IGESControl_Reader
from OCP.IGESGeom import IGESGeom_BSplineSurface
from OCP.STEPControl import STEPControl_Reader
from OCP.StepBasic import StepBasic_ProductDefinition
from OCP.TopAbs import TopAbs_COMPOUND, TopAbs_COMPSOLID, TopAbs_FACE, TopAbs_SHELL
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS, TopoDS_Iterator


def components(shape, depth=0):
    # The iterator composes parent locations and orientations on assembly instances.
    if depth > 64:
        raise ValueError("assembly exceeds 64 nesting levels")
    if shape.ShapeType() in (TopAbs_COMPOUND, TopAbs_COMPSOLID):
        children = []
        it = TopoDS_Iterator(shape, True, True)
        while it.More():
            children.append(it.Value())
            it.Next()
        # IGES often describes one body as a collection of trimmed faces.
        if any(child.ShapeType() != TopAbs_FACE for child in children):
            for child in children:
                yield from components(child, depth + 1)
            return
    yield shape


def sew_iges_body(shape):
    # Trimmed IGES faces can describe one body without shared edge topology.
    # Mesh shared curves once to avoid cracks from independent sampling.
    if shape.ShapeType() != TopAbs_COMPOUND:
        return shape
    count = 0
    for _ in faces(shape):
        count += 1
        if count > 2048:
            return shape
    if count < 2:
        return shape
    sewing = BRepBuilderAPI_Sewing(0.00001)  # millimetres
    sewing.Add(shape)
    sewing.Perform()
    shell = sewing.SewedShape()
    # Only use a single closed shell that retained every input face. Leave
    # sheets, assemblies and ambiguous joins in their original form.
    if (not shell.IsNull() and shell.ShapeType() == TopAbs_SHELL
            and not sewing.NbFreeEdges() and not sewing.NbMultipleEdges()
            and not sewing.NbDeletedFaces() and sum(1 for _ in faces(shell)) == count
            and BRepCheck_Analyzer(shell).IsValid()):
        return shell
    return shape


def face_normal(a, b, c):
    x, y, z = (q - p for p, q in zip(a, b))
    u, v, w = (q - p for p, q in zip(a, c))
    return y * w - z * v, z * u - x * w, x * v - y * u


def facet_levels(reader, roots):
    # The native IGES exporter writes one bilinear patch per triangle. The
    # last two poles coincide. Meshing that singular edge produces slivers,
    # so reconstruct the exact triangle from its poles and group by level.
    layers = {}
    for i in range(1, roots + 1):
        patch = reader.RootForTransfer(i)
        if not (isinstance(patch, IGESGeom_BSplineSurface)
                and patch.DegreeU() == patch.DegreeV() == 1
                and patch.NbPolesU() == patch.NbPolesV() == 2
                and not patch.HasTransf()
                and patch.Pole(0, 1).Coord() == patch.Pole(1, 1).Coord()
                and all(patch.Weight(u, v) == 1 for u in range(2) for v in range(2))):
            raise ValueError("invalid Feta IGES triangle patch")
        model = layers.setdefault(patch.Level(), dict(type="mesh", positions=[], normals=[], indices=[]))
        points = [metres(patch.Pole(u, v).Coord()) for u, v in [(0, 0), (1, 0), (0, 1)]]
        normal = face_normal(*points)
        if not any(normal):
            raise ValueError("degenerate Feta IGES patch")
        start = len(model["positions"])
        model["indices"].extend([start, start + 1, start + 2])
        model["positions"].extend(points)
        model["normals"].extend([normal] * 3)
    for level, model in layers.items():
        yield f"level_{level}", model


def read(path):
    # STEPControl imports embedded shapes only. XCAF's automatic external
    # document resolution is deliberately not part of this reader.
    reader = IGESControl_Reader() if path.suffix.lower() in (".igs", ".iges") else STEPControl_Reader()
    if reader.ReadFile(str(path)) != IFSelect_RetDone:
        raise ValueError("Open CASCADE could not read the CAD file")
    roots = reader.NbRootsForTransfer()
    if isinstance(reader, IGESControl_Reader):
        header = reader.Model().GlobalSection()
        if (header.SendName() and header.SendName().ToCString() == "Feta"
                and header.UnitValue() == header.Scale() == 1
                and roots and isinstance(reader.RootForTransfer(1), IGESGeom_BSplineSurface)):
            if 3 * roots > 1000000:
                raise ValueError("IGES triangle patches exceed one million vertices")
            yield from facet_levels(reader, roots)
            return
        if roots > 512:
            if reader.TransferRoots() != roots:
                raise ValueError("failed to translate all IGES surfaces")
            yield "surfaces", reader.OneShape()
            return
    if roots > 512:
        raise ValueError("CAD input exceeds 512 roots")
    for i in range(1, roots + 1):
        root = reader.RootForTransfer(i)
        name = f"part_{i:03}"
        if isinstance(root, StepBasic_ProductDefinition):
            label = root.Formation().OfProduct().Name()
            if label:
                name = label.ToCString() or name
        previous = reader.NbShapes()
        if not reader.TransferOneRoot(i) or reader.NbShapes() <= previous:
            raise ValueError(f"failed to translate CAD root {i}")
        for j in range(previous + 1, reader.NbShapes() + 1):
            for shape in components(reader.Shape(j)):
                if isinstance(reader, IGESControl_Reader):
                    shape = sew_iges_body(shape)
                yield name, shape


def faces(shape):
    it = TopExp_Explorer(shape, TopAbs_FACE)
    while it.More():
        yield TopoDS.Face_s(it.Current())
        it.Next()


def metres(coords):
    return [x / 1000 for x in coords]

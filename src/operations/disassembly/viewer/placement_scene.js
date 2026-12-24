// The embedded scene has already passed Feta's validators and unit conversion.
// Mirror the translation in src/semantic/transform.rs on native definitions.
// Rebuild in Feta for tessellation precision, topology and clearance checks.
function placedScene(source,name,offsetM) {
  return shiftedScene(source,new Map([[name,offsetM]]));
}

function shiftedScene(source,moves) {
  let offsetM;
  function xyz(point) {
    if(!Array.isArray(point) || point.length!==3) throw Error('Expected XYZ in metres.');
    for(const x of point) {
      if(!Number.isFinite(x) || Math.abs(x)>1e9) throw Error('Position outside coordinate bounds.');
    }
    return point;
  }
  function move(p) {
    return xyz(xyz(p).map((v,k)=>v+offsetM[k]));
  }
  function translate(s) {
    switch(s.type) {
      case 'box':
      case 'ellipsoid':
        s.center=move(s.center);
        break;
      case 'lathe':
      case 'profile_extrusion':
        // Profiles and holes use local coordinates relative to this origin.
        s.origin=move(s.origin);
        break;
      case 'radial_pattern':
        s.origin=move(s.origin);
        translate(s.shape);
        break;
      case 'loft':
        for(const ring of s.rings) ring.center=move(ring.center);
        break;
      case 'section_loft':
        s.sections=s.sections.map(row=>row.map(move));
        break;
      case 'spline_surface':
        s.grid=s.grid.map(row=>row.map(move));
        break;
      case 'mesh':
        s.positions=s.positions.map(move);
        break;
      case 'mesh_buffer':
        // Keep the compressed residuals and preserve Rust's operation order.
        xyz(s.origin);
        s.offset=xyz(xyz(s.offset).map((v,k)=>(s.origin[k]+v+offsetM[k])-s.origin[k]));
        break;
      default:
        throw Error('Unsupported shape for placement.');
    }
  }
  if([source,...source.parts].some(p=>p.unit!==undefined && p.unit!=='m'))
    throw Error('Placement needs a scene in metres.');
  const scene={...source,parts:source.parts.map(part=>structuredClone(part))};
  for(const [name,delta] of moves) {
    const targets=scene.parts.filter(p=>p.name===name);
    if(targets.length!==1) throw Error('Choose one named part.');
    offsetM=xyz(delta);
    translate(targets[0].shape);
  }
  return scene;
}

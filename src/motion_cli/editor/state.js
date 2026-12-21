// Only explicit part handles enter the browser. Feta resolves selectors once,
// when the HTML is built against the original scene and semantic groups.
function createMotion(scene, initial) {
  const parts = new Map(scene.parts.map(p => [p.name,p]));
  const checks = JSON.stringify(initial.checks ?? []);
  const history = [], future = [];
  const limit = 16 << 20;
  let state, gesture;
  const fail = message => { throw Error(message); };
  function known(obj,fields) {
    if (!obj || typeof obj !== 'object' || Array.isArray(obj) ||
        Object.keys(obj).some(name => !fields.includes(name)))
      fail('Open a motion plan exported from this editor.');
  }
  function validName(name) {
    if (typeof name !== 'string' || !name || name.trim() !== name ||
        /^\$(?!\$)|[\x00-\x1f\x7f-\x9f\p{Cs}]/u.test(name) ||
        new Blob([name.startsWith('$$') ? name.slice(1) : name]).size > 128)
      fail('Use a name of 1–128 bytes without control characters, outer spaces or a single leading $.');
  }
  function prepare(plan) {
    known(plan,['name','duration','fps','joints','checks']);
    if (!Array.isArray(plan.joints)) fail('Choose a motion plan containing joints.');
    if (JSON.stringify(plan.checks ?? []) !== checks || plan.checks === null)
      fail('This plan has different checks. Open it with feta animate --editor.');
    validName(plan.name);
    const owners = new Map();
    for (const j of plan.joints) {
      known(j,['id','parts','kind','axis','pivot','keys','limits','drive','parent','ease','end','to']);
      validName(j.id);
      if (j.drive != null) known(j.drive,['joint','ratio','offset']);
      if (!Array.isArray(j.parts)) fail('Use an explicit list of parts.');
      for (const item of j.parts) {
        if (typeof item !== 'string' || !item.startsWith('part:') || !parts.has(item.slice(5)))
          fail('Unknown part. Use feta animate --editor to resolve selectors for this model.');
        const name = item.slice(5);
        if (owners.has(name)) fail('Part '+name+' is already assigned.');
        owners.set(name,j.id);
      }
      if (!j.parts.length && !plan.joints.some(child => child?.parent === j.id))
        fail('Each joint needs a part or a child.');
    }
    const rig = compileRig(plan);
    const bytes = new Blob([JSON.stringify(plan)]).size;
    if (bytes > limit) fail('Motion exceeds the 16 MiB replay limit.');
    return {plan,owners,rig,bytes};
  }
  const snapshot = () => {
    const {plan,active,part,time,bytes} = state;
    return {plan,active,part,time,bytes};
  };
  function install(next,token) {
    const compiled = prepare(next.plan);
    if (state && (!token || token !== gesture)) {
      history.push(snapshot());
      while (history.length > 60 || history.reduce((n,p) => n+p.bytes,0) > 2*limit) history.shift();
    }
    future.length = 0;
    gesture = token;
    state = {...next,...compiled};
    seek(next.time);
  }
  function restore(back) {
    const stack = back ? history : future;
    if (!stack.length) return;
    (back ? future : history).push(snapshot());
    const prior = stack.pop();
    gesture = null;
    state = {...prior,...prepare(prior.plan)};
  }
  function load(plan) {
    const first = plan?.joints?.[0];
    install({plan,active:first?.id,part:first ? first.parts?.[0]?.slice(5) : scene.parts[0].name,time:0});
  }
  function seek(t) {
    if (!Number.isFinite(t)) fail('Enter a time in seconds.');
    state.time = Math.max(0,Math.min(state.plan.duration,t));
  }
  function select(part,active=state.owners.get(part)) {
    state.part = part;
    state.active = active;
  }
  function choose(id) {
    const joint = state.plan.joints.find(j => j.id === id);
    if (joint) select(joint.parts[0]?.slice(5),id);
  }
  function edit(fn,token) {
    const next = snapshot();
    next.plan = structuredClone(state.plan);
    fn(next.plan.joints.find(j => j.id === next.active),next,next.plan);
    install(next,token);
  }
  function add(kind) {
    edit((_,next,plan) => {
      const hinge = kind === 'hinge';
      let n = 1;
      while (plan.joints.some(j => j.id === kind+' '+n)) n++;
      const id = kind+' '+n;
      const reach = hinge ? 90 : Math.max(...scene.half)*.4;
      const joint = {id,kind,parts:['part:'+next.part],axis:hinge ? [0,1,0] : [1,0,0],ease:'smooth',
        keys:[[0,0],[plan.duration/2,reach],[plan.duration,0]]};
      if (hinge) joint.pivot = [...parts.get(next.part).center];
      plan.joints.push(joint);
      next.active = id;
      next.time = plan.duration/2;
    });
  }
  function rename(id) {
    edit((joint,next,plan) => {
      const old = joint.id;
      if (plan.checks?.some(c => c.joint === old)) fail('A native check refers to this joint name.');
      for (const j of plan.joints) {
        if (j.parent === old) j.parent = id;
        if (j.drive?.joint === old) j.drive.joint = id;
      }
      joint.id = next.active = id;
    });
  }
  function remove() {
    edit((j,next,plan) => {
      if (plan.checks?.some(c => c.joint === j.id)) fail('A native check requires this joint.');
      if (plan.joints.some(other => other.parent === j.id || other.drive?.joint === j.id))
        fail('This joint moves another joint. Reassign its dependents first.');
      plan.joints.splice(plan.joints.indexOf(j),1);
      next.active = undefined;
      next.part ??= scene.parts[0].name;
    });
  }
  function key(value,token) {
    edit((j,next) => {
      const match = j.keys.find(k => Math.fround(k[0]) === Math.fround(next.time));
      if (match) {
        match[1] = value;
        next.time = match[0];
      } else {
        j.keys.push([next.time,value]);
        j.keys.sort((a,b) => a[0]-b[0]);
      }
    },token);
  }
  function move(i,t,token) {
    edit((j,next) => {
      j.keys[i][0] = t;
      next.time = t;
    },token);
  }
  function stretch(duration) {
    edit((_,next,plan) => {
      const retime = t => t === plan.duration ? duration : (t/plan.duration)*duration;
      for (const j of plan.joints) for (const k of j.keys ?? []) k[0] = retime(k[0]);
      next.time = retime(next.time);
      plan.duration = duration;
    });
  }
  load(initial);
  return {get state(){return state},get joint(){return state.plan.joints.find(j => j.id === state.active)},
    get undo(){return history.length},get redo(){return future.length},parts,
    load,restore,seek,select,choose,edit,add,rename,remove,key,move,stretch};
}

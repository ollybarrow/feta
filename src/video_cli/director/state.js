// Commit complete, validated storyboards. Preserve the old playhead with each
// undo step and coalesce pointer events belonging to one gesture.
function createEdit(camera, initial) {
  const undo = [], redo = [];
  let group, current;
  function load(board, frame) {
    const cuts = [];
    let count = 0;
    for (const shot of board.shots) {
      cuts.push(count);
      count += shot.frames;
    }
    current = {board,cuts,count};
    seek(frame);
  }
  function seek(frame) {
    const {cuts,count,board} = current;
    const pos = Math.min(count-1,Math.max(0,frame));
    const index = cuts.findLastIndex(start => start <= pos);
    const shot = board.shots[index], local = pos-cuts[index];
    const end = local*2 >= shot.frames;
    Object.assign(current,{frame:pos,index,shot,local,key:end?'to':'from'});
  }
  function snapshot() {
    return {board:current.board,frame:current.frame};
  }
  function restore(back) {
    const stack = back ? undo : redo;
    if (!stack.length) return;
    const previous = stack.pop();
    (back ? redo : undo).push(snapshot());
    group = undefined;
    load(previous.board,previous.frame);
  }
  function replace(input, frame=0, gesture) {
    const error = camera.validate(input);
    if (error) throw Error(error);
    const normalized = camera.normalize(input);
    if (current && JSON.stringify(normalized) !== JSON.stringify(current.board)) {
      if (!gesture || group !== gesture) {
        undo.push(snapshot());
        if (undo.length > 60) undo.shift();
      }
      group = gesture;
      redo.length = 0;
    }
    load(normalized,frame);
  }
  function change(apply, gesture) {
    const {board,index,local} = current;
    const next = camera.normalize(board);
    const target = {index,local};
    apply(next.shots[index],next.shots,target);
    const start = next.shots.slice(0,target.index).reduce((sum,s) => sum+s.frames,0);
    const offset = Math.min(target.local,next.shots[target.index].frames-1);
    replace(next,start+offset,gesture);
  }
  function move(type) {
    change((shot,_,target) => {
      if (type !== 'hold' && shot.frames < 2) shot.frames = current.board.fps*2;
      shot.to = [...shot.from];
      target.local = 0;
      if (type === 'push') {
        shot.to[2] = Math.min(20,Math.round(shot.from[2]*13500)/10000);
        shot.easing = 'smooth';
      } else if (type === 'orbit') {
        // Snap to 1/4096 degree so both keys are representable as f32.
        // Native playback then recognizes exactly one turn and skips the seam.
        const yaw = Math.round(shot.from[0]*4096)/4096;
        shot.from[0] = yaw;
        shot.to[0] = yaw + (yaw > 3240 ? -360 : 360);
        shot.easing = 'linear';
      }
    });
  }
  function arrange(action) {
    change((shot,shots,target) => {
      const i = target.index;
      if (action === 'earlier' || action === 'later') {
        const j = i + (action === 'earlier' ? -1 : 1);
        if (!shots[j]) return;
        [shots[i],shots[j]] = [shots[j],shots[i]];
        target.index = j;
      } else if (action === 'remove') {
        if (shots.length < 2) return;
        shots.splice(i,1);
        target.index = Math.min(i,shots.length-1);
        target.local = 0;
      } else if (action === 'copy' || action === 'add') {
        const pose = shot.frames === 1 ? shot.from : shot.to;
        const cut = action === 'copy' ? shot :
          {...shot,frames:current.board.fps*2,from:pose,to:pose,easing:'smooth'};
        shots.splice(i+1,0,cut);
        target.index++;
        target.local = 0;
      }
    });
  }
  replace(initial);
  return {get state(){return current},get undo(){return undo.length},get redo(){return redo.length},
    seek, restore, replace, change, arrange, move};
}

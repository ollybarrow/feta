function labels(on) {
  showLabels = on;
  $('labels').setAttribute('aria-pressed',on);
  if (displayed === index) draw();
}
$('labels').onclick = () => labels(!showLabels);
$('part').add(new Option('Select a part…',''));
for (const name of [...names.keys()].sort((a,b) => a.localeCompare(b))) {
  if (!names.get(name)) continue;
  $('part').add(new Option(name,name));
}
$('part').onchange = () => {
  const part = $('part').value;
  if (!part) { choose(-1); return; }
  if (!selectedCue()) { newCue(part); $('part').value = selectedCue()?.part || ''; return; }
  pauseFilm();
  remember();
  selectedCue().part = part;
  refresh();
};

for (const position of slots) {
  const btn = document.createElement('button');
  btn.value = position;
  btn.textContent = position[0].toUpperCase()+position.slice(1).replace(/[A-Z]/,m=>' '+m.toLowerCase());
  btn.onclick = () => {
    pauseFilm();
    remember();
    selectedCue().slot = position;
    refresh();
  };
  $('positions').append(btn);
}

for (const name of ['title','detail','start','end','fade','accent']) {
  const input = $(name);
  input.oninput = () => {
    pauseFilm();
    remember(name);
    const cue = selectedCue();
    if (name==='accent') plan.accent = input.value;
    else if (name==='title') cue.text = input.value;
    else if (name==='detail') {
      if (!input.value) delete cue.detail;
      else cue.detail = input.value;
    } else cue[name] = input.valueAsNumber;
    refresh(true);
  };
  input.onblur = () => { group = null; };
}
$('add').onclick = () => {
  choose(-1);
  say('Click a part in the frame or select one from the list.');
  $('part').focus();
};
$('remove').onclick = () => {
  remember();
  plan.cues.splice(selected,1);
  choose(-1);
  say('Label removed. Use Undo to bring it back.');
};
$('undo').onclick = () => revert(before,after);
$('redo').onclick = () => revert(after,before);

$('open').onclick = () => { pauseFilm(); $('file').click(); };
$('file').onchange = async () => {
  const file = $('file').files[0];
  if (!file) return;
  $('file').value = '';
  if (file.size>262144) return say('Choose a cue sheet no larger than 256 KiB.');
  try {
    const loaded = JSON.parse(await file.text());
    const error = validate(loaded);
    if (error) return say(error);
    remember();
    plan = loaded;
    const i = plan.cues.findIndex(c => onAt(c,current().frame));
    choose(i<0 ? 0 : i,true);
    say('Plan opened. Undo restores your previous labels.');
  } catch {
    say('Could not open the file. Choose a valid JSON cue sheet.');
  }
};

$('save').onclick = () => {
  pauseFilm();
  const error = validate(plan);
  if (error) return say(error);
  const file = new Blob([JSON.stringify(plan)],{type:'application/json'});
  const link = document.createElement('a');
  link.href = URL.createObjectURL(file);
  link.download = 'callouts.json';
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(link.href),30000);
  say('Use the downloaded plan with --callouts callouts.json on the same film.');
};
document.fonts.load('16px Ubuntu').then(() => { if (displayed===index) draw(); });
pauseFilm();
refresh();
seek(0);

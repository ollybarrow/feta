const rowPanel=$('rowPanel'), rowAxes=[...$('rowAxes').children], rowAdd=$('rowAdd');
let rowEdit=null;
function rowMessage(message,error=false) {
  $('rowStatus').textContent=message;
  $('rowStatus').classList.toggle('error',error);
}
function openRow() {
  resetProbe();
  caliper.hidden=true;
  rowPanel.hidden=false;
  rowEdit={members:new Set(),k:0};
  if(rowAdd.options.length===1)
    parts.forEach((p,i)=>rowAdd.add(new Option(p.name,String(i))));
  resetRow();
  canvas.focus({preventScroll:true});
}
function closeRow() {
  if(!rowEdit) return;
  rowEdit=null;
  rowPanel.hidden=true;
  caliper.hidden=false;
  clearHover();
  selectEntry();
  $('rowStart').focus({preventScroll:true});
  draw();
}
function chooseRowPart(p) {
  if(!p) return;
  const members=rowEdit.members;
  if(!members.delete(p)) {
    if(members.size===12) return rowMessage('Remove a part to change this row of 12.',true);
    members.add(p);
  }
  resetRow();
}
function resetRow() {
  const s=rowEdit, members=[...s.members];
  s.job=s.result=s.moves=null;
  s.before=false;
  if(!s.manual && members.length>1) {
    // Prefer the axis with the most room between its tightest neighbours.
    const room=rowAxes.map((_,k)=>{
      const order=rowOrder(members,k);
      return Math.min(...order.slice(1).map((b,i)=>rowSpace(order[i],b,k)));
    });
    s.k=room.indexOf(Math.max(...room));
  }
  s.order=rowOrder(members,s.k);
  rowAxes.forEach((node,k)=>node.setAttribute('aria-pressed',k===s.k));
  parts.forEach((p,i)=>{
    const included=s.members.has(p);
    p.entry.setAttribute('aria-pressed',included);
    rowAdd.options[i+1].disabled=included;
  });
  rowAdd.value='';
  rowAdd.disabled=members.length===12;
  const list=$('rowChips');
  list.replaceChildren();
  s.order.forEach((p,i)=>{
    const button=document.createElement('button');
    const label=document.createElement('span');
    label.textContent=(i+1)+'  '+p.name;
    button.append(label);
    button.title='Remove '+p.name;
    button.setAttribute('aria-label',button.title);
    button.classList.toggle('fixed',members.length>=3 && (i===0 || i===members.length-1));
    button.onclick=()=>{chooseRowPart(p);rowAdd.focus({preventScroll:true})};
    list.append(button);
  });
  $('rowClear').disabled=!members.length;
  $('rowSolve').hidden=false;
  $('rowSolve').disabled=members.length<3;
  $('rowBefore').hidden=$('rowRecipe').hidden=$('rowScene').hidden=true;
  rowMessage(members.length<3?'Pick 3–12 parts in the scene or by name.':
    'Keep 1 and '+members.length+' fixed · Move '+(members.length-2)+' along '+'XYZ'[s.k]);
  draw();
}

function rowView(before) {
  const s=rowEdit, r=s.result;
  s.before=before;
  s.moves=before?null:r.moves;
  const toggle=$('rowBefore');
  toggle.hidden=false;
  toggle.textContent=before?'Preview':'Before';
  toggle.setAttribute('aria-pressed',before);
  $('rowSolve').hidden=true;
  $('rowScene').hidden=$('rowRecipe').hidden=false;
  $('rowScene').disabled=$('rowRecipe').disabled=before;
  const gaps=(before?r.before:r.hits).map(hit=>hit.mm);
  const low=Math.min(...gaps), high=Math.max(...gaps);
  rowMessage(before?'Original gaps · '+dimNumber(low)+' – '+dimNumber(high)+' mm':
    gaps.length+' gaps · '+dimNumber(low)+' mm each · Ends fixed');
  draw();
}
$('rowSolve').onclick=async ()=>{
  const s=rowEdit, job=s.job={};
  const active=()=>rowEdit===s && s.job===job;
  $('rowSolve').disabled=true;
  rowMessage('Measuring adjacent surfaces…');
  try {
    const result=await equalRow(s.order,s.k,active);
    if(!active()) return;
    s.result=result;
    rowView(false);
  } catch(error) {
    if(active()) {
      rowMessage(error.message,true);
      $('rowSolve').disabled=false;
    }
  }
};
$('rowStart').onclick=openRow;
$('rowBack').onclick=closeRow;
$('rowClear').onclick=()=>{rowEdit.members.clear();rowEdit.manual=false;resetRow()};
rowAxes.forEach((button,k)=>button.onclick=()=>{
  rowEdit.k=k;
  rowEdit.manual=true;
  resetRow();
});
rowAdd.onchange=()=>{if(rowAdd.value!=='') chooseRowPart(parts[Number(rowAdd.value)])};
$('rowBefore').onclick=()=>rowView(!rowEdit.before);
$('rowRecipe').onclick=()=>{
  download('recipe.json',rowRecipe(source,rowEdit.order,rowEdit.k));
  rowMessage('Verify the recipe with the original scene.');
};
$('rowScene').onclick=()=>{
  try {
    const moves=new Map([...rowEdit.moves].map(([p,d])=>[p.name,d]));
    download('scene.json',shiftedScene(source,moves));
    rowMessage('Saved a preview. Rebuild in Feta to verify the gaps.');
  } catch(error) {
    rowMessage(error.message,true);
  }
};

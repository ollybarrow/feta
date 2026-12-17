function alerts(parent,messages) {
  if(!messages?.length) return;
  const ul=add(parent,'ul');
  for(const text of messages) add(ul,'li',text);
}
function gaps(parent,item) {
  const options=isTray(item)?wires:trays;
  if(!options.length) return;
  const row=add(parent,'div','','gaps');
  add(row,'small',isTray(item)?'Wire clearance':'Tray clearance');
  for(const other of options) {
    const gap=isTray(item)?trayGap(item,other):trayGap(other,item);
    const link=button(row,'',()=>choose(other,true));
    swatch(link,other);
    const value=gap < -1e-9?'Overlap':Number(Math.max(0,gap).toFixed(3))+' mm';
    add(link,'span',other.name+' · '+value);
    link.classList.toggle('warn',gap+1e-9<(data.clearance_mm??0));
    link.title='Closest gap from the outside of the wire to the tray floor or sides';
  }
}
function details() {
  const root=el('details');
  root.replaceChildren();
  const row=add(root,'div','','row');
  const title=add(row,'h2');
  const actions=add(row,'div','','actions');
  const stats=add(root,'div','','stats');
  function metric(key,value) {
    const field=add(stats,'div');
    add(field,'span',key);
    if(value!==undefined) add(field,'strong',value);
    return field;
  }
  if(selected===data) {
    title.textContent='Wiring checks';
    add(root,'p','Review these checks with the wiring plan before assembly.');
    alerts(root,data.warnings);
    if(!data.warnings.length) add(root,'p','No routing warnings. Verify physical fit and pin assignments independently.');
  } else if(!selected) {
    title.textContent=data.name;
    metric('Connectors',connectors.length);
    metric('Wires',wires.length);
    metric('Nets',data.nets?.length??nets.size);
    if(ties.length) metric('Cable ties',ties.length);
    if(trays.length) metric('Trays',trays.length);
    if(sleeves.length) metric('Sleeves',sleeves.length);
    if(data.clearance_mm!=null) metric('Required clearance',mm(data.clearance_mm));
    metric('Total cut',mm(data.total_cut_mm));
    metric('Unused pins',connectors.reduce((n,c)=>n+c.pins.filter(p=>!links.has(c.name+'.'+p.name)).length,0));
    add(root,'p','Routes use the model coordinates. Connector bodies are simplified. Select one to review its pinout.','muted');
  } else {
    const item=selected;
    swatch(title,item);
    add(title,'span',item.name);
    if(isWire(item)) {
      const entry=add(metric('Endpoints'),'div','','entry');
      for(const id of [item.from,item.to]) {
        if(id===item.to) add(entry,'small','→');
        button(entry,id,()=>choose(endpoints.get(id),true));
      }
      metric('Net',item.net);
      metric('Cut length',mm(item.cut_mm));
      metric('Route',mm(item.route_mm));
      metric('Diameter',mm(item.diameter_mm));
      if(item.awg!=null) metric('AWG',item.awg);
      metric('Min. bend',item.min_bend_mm==null?'Straight':mm(item.min_bend_mm));
      if(item.auto_route!=null) metric('Routing',routeType(item));
      const cover=sleeve(item);
      if(cover) {
        const jacket=add(metric('Sleeve'),'div','','entry');
        swatch(jacket,cover);
        add(jacket,'strong',cover.name);
        metric('Outside diameter',mm(outside(item)));
        metric('Sleeve wall',mm(cover.wall_mm));
        metric('Sleeve length',mm(cover.length_mm));
      }
      const attached=ties.filter(t=>t.wires.includes(item.name));
      if(attached.length) metric('Cable ties',attached.map(t=>t.name).join(', '));
      gaps(root,item);
      if(item.via_mm?.length) {
        const panel=add(root,'details');
        panel.ontoggle=()=>{
          if(panel.open) {
            const overflow=panel.getBoundingClientRect().bottom-root.getBoundingClientRect().bottom;
            if(overflow>0) root.scrollTop+=Math.min(overflow+8,panel.getBoundingClientRect().top-root.getBoundingClientRect().top);
          }
          schedule();
        };
        add(panel,'summary',item.via_mm.length+' route guide'+(item.via_mm.length===1?'':'s')+' · X, Y, Z in mm');
        const coords=add(panel,'ol');
        for(const guide of item.via_mm) add(coords,'li',guide.map(fmt).join(', '));
      }
      alerts(root,item.warnings);
    } else if(isTray(item)) {
      metric('Length',mm(item.length_mm));
      metric('Inside width × depth',inner(item));
      metric('Wall',mm(item.wall_mm));
      if(data.clearance_mm!=null) metric('Required clearance',mm(data.clearance_mm));
      gaps(root,item);
    } else {
      add(title,'small',item.kind+' · '+mm(item.pitch_mm)+' pitch');
      const pinout=add(root,'div','','pinout');
      for(const p of item.pins) {
        const id=item.name+'.'+p.name;
        const matches=links.get(id)??[];
        for(const w of matches.length?matches:[null]) {
          const pin=button(pinout,'',()=>choose(w,true));
          if(w) swatch(pin,w);
          else pin.disabled=true;
          add(pin,'b',p.name);
          add(pin,'span',w?w.net+' · '+w.name:(p.net?p.net+' · Unwired':'Unused'));
          pin.title=w?id+' → '+(w.from===id?w.to:w.from):id;
        }
      }
    }
  }
  if(selected) button(actions,'Clear',()=>choose(null));
  button(actions,viewTable?'3D view':'Cut list',toggleTable);
  root.scrollTop=0;
}
function browse(next) {
  mode=next;
  for(const tab of Object.keys(labels)) el(tab).setAttribute('aria-pressed',tab===mode);
  list();
}
function choose(item,jump=false) {
  selected=item??null;
  if(jump && item) {
    el('search').value=filter='';
    browse(isTray(item)?'trays':isWire(item)?'wires':'connectors');
    const current=el('list').querySelector('[aria-pressed=true]');
    if(current) el('list').scrollTop=current.offsetTop-el('list').offsetTop;
  } else {
    const items=labels[mode].filter(match);
    for(const [i,b] of el('list').querySelectorAll('button').entries()) b.setAttribute('aria-pressed',items[i]===selected);
  }
  details();
  if(viewTable) table();
  schedule();
}
function toggleTable() {
  viewTable=!viewTable;
  el('tablePane').hidden=!viewTable;
  el('table').textContent=viewTable?'3D view':'Cut list';
  el('table').setAttribute('aria-pressed',viewTable);
  el('canvas').hidden=viewTable;
  document.querySelector('.tools').hidden=viewTable;
  if(viewTable) table();
  details();
  schedule();
}

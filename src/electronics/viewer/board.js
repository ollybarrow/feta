function shape(parent,tag,attrs,text){
  const e=document.createElementNS('http://www.w3.org/2000/svg',tag);
  for(const [k,v] of Object.entries(attrs)) e.setAttribute(k,v);
  if(text!=null) e.textContent=text;
  parent.append(e);
  return e;
}
function draw(){
  board.replaceChildren();
  shape(board,'rect',{width:W,height:H,fill:'#15544d',stroke:'#85cec2','stroke-width':.12});
  const net=active&&!isPart(active)?active.name:null;
  const hot='#fff485';
  // Both copper layers are projected onto the same front view.
  for(const [layer,on,ink] of [['B.Cu',layers.back,'#57bdff'],['F.Cu',layers.front,'#ffa857']]){
    if(!on) continue;
    for(const t of traces){
      if(t.layer!==layer) continue;
      const path=shape(board,'polyline',{points:t.points_mm.join(' '),fill:'none',stroke:t.net===net?hot:ink,
        'stroke-width':t.width_mm,'stroke-linecap':'round','stroke-linejoin':'round',opacity:net&&net!==t.net ? .24:.96});
      if(t.net) path.dataset.net=t.net;
      shape(path,'title',{},t.net+' · '+layer+' · '+mm(t.width_mm));
    }
  }
  const bodies=shape(board,'g',{}),pads=shape(board,'g',{}),labels=shape(board,'g',{});
  for(const c of components){
    const [x,y]=c.at_mm,[w,h]=c.body_mm;
    const attrs={transform:'translate('+x+' '+y+') rotate('+(-c.rotation_deg)+')','data-ref':c.reference};
    const selected=active===c, dim=active&&!selected&&(!net||!c.pads.some(p=>p.net===net));
    if(layers.parts){
      const g=shape(bodies,'g',attrs);
      const body=shape(g,'rect',{x:-w/2,y:-h/2,width:w,height:h,rx:Math.min(.25,w/8,h/8),
        fill:color(c.color,'#192734'),'fill-opacity':dim ? .27:.86,
        stroke:selected?hot:'#deefe9','stroke-width':selected ? .22:.08,'stroke-opacity':dim ? .3:1});
      shape(body,'title',{},c.reference+' · '+c.value+' · '+c.footprint);
    }
    const g=shape(pads,'g',attrs);
    for(const p of c.pads){
      const [px,py]=p.at_mm,[pw,ph]=p.size_mm;
      if(layers.front||(p.drill_mm>0&&layers.back)){
        const match=p.net===net;
        const pad=shape(g,'rect',{x:px-pw/2,y:py-ph/2,width:pw,height:ph,rx:p.shape==='rect'?0:Math.min(pw,ph)/2,
          fill:match?hot:'#edc371',stroke:match||selected?'#fff6b9':'#8e632a','stroke-width':match||selected ? .12:.055,
          opacity:net&&!match ? .32:1});
        if(p.net) pad.dataset.net=p.net;
        shape(pad,'title',{},c.reference+'.'+p.pin+' · '+(p.net||'Unassigned')+' · '+(p.drill_mm?'Ø '+mm(p.drill_mm):'SMD'));
      }
      if(p.drill_mm>0) shape(g,'circle',{cx:px,cy:py,r:p.drill_mm/2,fill:'#101c29','pointer-events':'none'});
    }
    if(layers.silk){
      const a=c.rotation_deg*Math.PI/180;
      const offset=(Math.abs(w*Math.sin(a))+Math.abs(h*Math.cos(a)))/2;
      const fs=Math.min(Math.max(W/48,.75),1.5);
      shape(labels,'text',{x,y:y-offset-.28,fill:selected?hot:'#f7fffa',opacity:dim ? .36:1,
        'font-family':'monospace','font-size':fs,'font-weight':700,'text-anchor':'middle',
        stroke:'#133630','stroke-width':fs*.22,'paint-order':'stroke'},c.reference);
    }
  }
  for(const h of holes){
    const [cx,cy]=h.at_mm;
    const bore=shape(board,'circle',{cx,cy,r:h.diameter_mm/2,fill:'#101c29',stroke:'#80beae','stroke-width':.1});
    shape(bore,'title',{},'Ø '+mm(h.diameter_mm));
  }
}

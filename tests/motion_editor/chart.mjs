import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {runInNewContext} from 'node:vm';

const source=readFileSync(new URL('../../src/motion_cli/editor/chart.js',import.meta.url),'utf8');
const {nearestSample,chartTime,drawClearance}=runInNewContext(
  source+'\n({nearestSample,chartTime,drawClearance})',{devicePixelRatio:2});
const report={times:[0,.25,.375,1,2],duration:2};
function fixture(width) {
  const markers=[], segments=[], regions=[], labels=[];
  const ctx={
    scale(){}, beginPath(){}, setLineDash(){},
    moveTo(x,y){ this.point=[x,y]; },
    lineTo(x,y){ segments.push([this.point,[x,y]]); this.point=[x,y]; },
    arc(x,y){ this.dot={x,y}; },
    fill(){ markers.push({...this.dot,color:this.fillStyle}); },
    stroke(){},
    fillRect(x,y,w,h){ regions.push({x,y,w,h}); },
    fillText(s){ labels.push(s); }
  };
  const canvas={
    getBoundingClientRect:()=>({width,height:86,left:120}),
    getContext:()=>ctx
  };
  return {canvas,markers,segments,regions,labels};
}

test('nearest sample includes off-frame keys, clamps to endpoints and breaks ties earlier',()=>{
  const {times}=report;
  assert.equal(nearestSample(times,-1),0);
  assert.equal(nearestSample(times,.3125),1);
  assert.equal(nearestSample(times,.313),2);
  assert.equal(nearestSample(times,.375),2);
  assert.equal(nearestSample(times,4),4);
});

test('scrubbing follows plotted seconds on narrow and wide high-density displays',()=>{
  for (const w of [250,1600]) {
    const {canvas,markers}=fixture(w);
    const track={min:0,probe:0,samples:report.times.map(()=>null),violations:[]};
    drawClearance(canvas,report,track,null);
    assert.equal(canvas.width,w*2);
    assert.equal(canvas.height,172);
    assert.equal(markers.length,report.times.length);
    const {left}=canvas.getBoundingClientRect();
    assert.equal(chartTime(canvas,report,left),0);
    assert.equal(chartTime(canvas,report,left+w),report.duration);
    for (const [i,{x}] of markers.entries()) {
      assert.equal(chartTime(canvas,report,left+x),report.times[i]);
    }
  }
});

test('a missing measurement breaks the curve and contact remains visible at zero minimum',()=>{
  const {canvas,markers,segments,regions,labels}=fixture(600);
  const good={distance:.01,pass:true}, contact={distance:0,pass:false};
  drawClearance(canvas,report,{min:0,probe:.02,
    samples:[good,null,good,contact,contact],violations:[{first:3,last:4}]},3);
  const [left,gap,right,first,last]=markers;
  assert.deepEqual(markers.at(-1),first);
  assert.ok(gap.y<left.y && left.y===right.y && right.y<first.y);
  assert.notEqual(first.color,right.color);
  assert.ok(labels.includes('>20 mm') && labels.includes('0 mm'));
  const shade=regions.at(-1);
  assert.ok(shade.x>right.x && shade.x<=first.x && shade.x+shade.w>=last.x);
  const bridge=segments.some(([[x1,y1],[x2,y2]])=>
    x1===left.x && y1===left.y && x2<=right.x && y2<=right.y);
  assert.equal(bridge,false);
});

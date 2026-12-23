// Coordinates in room units. Directional depth from the same triangles that
// move on screen, projected onto the back wall and plank floor.
const lightFrame=`
  vec2 lightUV(vec3 p) {
    return vec2(.5,.35)+(p.xy+vec2(.36,-.87)*p.z)/vec2(6.4,5.2);
  }
`;
const stageVertex=`
  attribute vec3 vertex, normal, tint;
  uniform vec3 origin, scale, roomOrigin;
  uniform mat3 basis;
  uniform float unit, outline;
  varying vec3 P,N,paint;
  void main(){
    P=(vertex-roomOrigin)/unit;
    paint=tint;
    N=normal;
    gl_Position=vec4((basis*(vertex-origin+normal*outline))*scale,1.);
  }
`;
const stageFragment=`
  #ifdef GL_FRAGMENT_PRECISION_HIGH
  precision highp float;
  #else
  precision mediump float;
  #endif
  varying vec3 P,N,paint;
  uniform vec3 eye;
  uniform int kind;
  uniform sampler2D shadows;
  uniform float outline;
  ${lightFrame}
  float hash(vec2 p) {
    vec3 a=fract(vec3(p.xyx)*vec3(.1031,.1030,.0973));
    a+=dot(a,a.yzx+33.33);
    return fract((a.x+a.y)*a.z);
  }
  float noise(vec2 p) {
    vec2 i=floor(p), f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),
      mix(hash(i+vec2(0,1)),hash(i+1.),f.x),f.y);
  }
  vec3 parquet(vec2 q) {
    vec2 cell=q*8., tile=floor(cell);
    float d=mod(tile.x-tile.y,10.);
    bool horiz=d<5.;
    vec2 grain=horiz?cell.xy:cell.yx;
    float j=horiz?d:9.-d;
    vec2 key=floor(grain)-vec2(j,0.);
    float id=hash(key);
    vec2 uv=fract(grain)+vec2(j,0.);
    float edge=min(min(uv.x,5.-uv.x),min(uv.y,1.-uv.y));
    float seam=smoothstep(0.,.035,edge);
    float wave=noise(uv*vec2(.8,2.)+id*33.);
    float knot=noise(uv*vec2(1.5,6.)+id*41.);
    float fibre=sin(uv.y*110.+11.*wave+4.*knot);
    float tone=.86+.32*id+.2*(wave-.5)+.14*(knot-.5)+.039*fibre;
    float window=exp(-.27*dot(q-vec2(-1.,2.),q-vec2(-1.,2.)));
    return vec3(.626,.461,.318)*tone*(.81+.19*seam)+vec3(.14,.128,.115)*window;
  }
  float shadow() {
    vec2 uv=lightUV(P);
    if(uv.x<0. || uv.y<0. || uv.x>1. || uv.y>1.) return 0.;
    vec4 sampleA=texture2D(shadows,uv,1.);
    float dist=sampleA.r/max(.001,sampleA.a)*6.-P.z;
    float penumbra=smoothstep(.015,.45,dist);
    vec4 soft=texture2D(shadows,uv,3.15);
    float behind=soft.r/max(.001,soft.a)*6.-P.z;
    float coverage=mix(sampleA.a,soft.a,.64+.3*penumbra);
    return coverage*smoothstep(-.01,.042,max(dist,behind));
  }
  void main(){
    if(kind==3) {gl_FragColor=vec4(0.);return;}
    vec3 n=normalize(N);
    vec3 rgb=paint;
    if(kind==0) {
      n=-n;
      float edge=min(3.-abs(P.x),min(P.z,5.-P.z));
      if(n.y>.5) {
        rgb=parquet(P.xz);
        rgb*=.8+.2*smoothstep(0.,.26,edge);
      } else {
        float seam=abs(n.x)>.5?min(P.z,5.-P.z):3.-abs(P.x);
        float light=.97+.046*noise(P.xy*.65)-.035*abs(P.x)/3.;
        light-=.09*exp(-4.*seam)+.07*exp(-5.*max(0.,P.y-.09));
        rgb=vec3(.918,.888,.819)*light;
        if(P.y<.096) rgb=vec3(.96,.93,.87)*(.95+.05*smoothstep(.08,.096,P.y));
        if(n.y<-.5) rgb=vec3(.86,.8,.74);
      }
      rgb*=1.-.30*shadow();
      rgb+=(hash(gl_FragCoord.xy)-.5)*.012;
    } else if(kind==1) {
      // Hide the fixtures belonging to the cut-away walls, including their frames.
      if((P.z<.65 && eye.z<0.) || (P.z>4.6 && eye.z>0.) ||
         (P.x< -2.25 && eye.x<0.)) discard;
      rgb*=.88+.17*dot(n,normalize(vec3(-.45,1.,.55)));
      if(paint.r>paint.b+.18 && paint.r<.92) rgb*=.91+.13*noise(vec2(P.x*6.,P.y*160.+P.z*81.));
    } else if(outline>0.) {
      rgb=vec3(.23,.24,.28);
    } else {
      float light=max(0.,dot(n,normalize(vec3(-.5,1.,.6))));
      rgb=rgb*(.9+.11*light)+vec3(.02,.025,.04);
    }
    gl_FragColor=vec4(rgb,1.);
  }
`;
const ridgeLivery=`
    vec3 finish(vec3 base) {
      float x=localPoint.x, y=localPoint.y, z=localPoint.z+.089;
      vec3 accent=vec3(.934,.365,.17), ivory=vec3(.975,.967,.905);
      // Ridge livery is a local-space presentation layer, never extra faces.
      if(z>.009 && abs(x)<.52)
        return z>.047 && abs(y)<.107 ? accent : vec3(.175,.21,.24);
      float band=x-.51*y;
      if(band>.515) return accent;
      if(abs(band-.459)<.035 || abs(band+.47)<.027) return ivory;
      if(abs(band-.395)<.006 || abs(band+.413)<.006) return accent;
      if(abs(x)+y*.57<.046 && y>-.064) return y>.044?accent:ivory;
      return base;
    }
`;

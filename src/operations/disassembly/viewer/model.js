// Apply the same X rotation to local coordinates in the visible, ID and
// shadow passes. The YZ rotation matrix uses column-major GLSL order.
const partRotation=`
  uniform vec2 tilt;
  vec3 rotatePart(vec3 v) {
    return vec3(v.x, mat2(tilt.x,tilt.y,-tilt.y,tilt.x)*v.yz);
  }
`;
function setPartTilt(gl,uniform,angle=0) {
  gl.uniform2f(uniform,Math.cos(angle),Math.sin(angle));
}

function modelProgram(gl) {
  return linkProgram(gl,`
    ${partRotation}
    attribute vec3 position, normal;
    uniform mat3 basis;
    uniform vec3 center, scale;
    varying mediump vec3 n,localPoint;
    void main() {
      localPoint=position;
      n = basis * rotatePart(normal);
      gl_Position = vec4((basis * (rotatePart(position) + center)) * scale,1.);
    }
  `,`
    #ifdef GL_FRAGMENT_PRECISION_HIGH
      precision highp float;
    #else
      precision mediump float;
    #endif
    uniform vec3 color;
    uniform float highlight;
    uniform bool pick, ridge;
    varying mediump vec3 n,localPoint;
    ${ridgeLivery}
    void main() {
      if (pick) {
        // At most 120 parts. Store the ID in red and depth in green and blue.
        float z = gl_FragCoord.z*255.;
        gl_FragColor = vec4(color.r,floor(z)/255.,fract(z),1.);
        return;
      }
      vec3 N = normalize(n);
      if (N.z < 0.) N = -N;
      float light = .62 + .34 * max(0.,dot(N,normalize(vec3(-.55,.88,.52)))) + .16*N.y;
      float sheen = .16*pow(max(0.,dot(N,normalize(vec3(-.28,.45,.82)))),18.);
      float rim = pow(1. - max(0.,N.z),3.);
      vec3 rgb = (ridge?finish(color):color)*light + vec3(.06,.09,.12)*(1.-light) + sheen + rim*.12;
      if(ridge && localPoint.z<-.08)
        rgb+=.29*exp(-23.*pow(abs(localPoint.x+.17+.48*n.x),2.))*max(0.,n.z);
      if(highlight>0.) rgb = mix(rgb,vec3(1.,.62,.13)*light,.72)+.08;
      if(highlight<0.) rgb = mix(rgb,vec3(.78,.85,.85),.54);
      gl_FragColor = vec4(rgb,1.);
    }
  `);
}

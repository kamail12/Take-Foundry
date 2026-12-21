import * as T from 'three'
const noise = `
float hash(vec2 p){vec3 a=fract(vec3(p.xyx)*.1031);a+=dot(a,a.yzx+33.33);return fract((a.x+a.y)*a.z);}
float noise(vec2 p){
 vec2 i=floor(p),f=fract(p); f=f*f*(3.-2.*f);
 return mix(mix(hash(i),hash(i+vec2(1,0)),f.x),mix(hash(i+vec2(0,1)),hash(i+vec2(1)),f.x),f.y);
}
float fbm(vec2 p){return noise(p)*.54+noise(p*2.35)*.27+noise(p*5.7)*.14+noise(p*14.)*.05;}
`
export const uniforms = {
  time: { value: 0 },
  crest: { value: 0 },
  amp: { value: 1 },
  boat: { value: new T.Vector3() },
  escort: { value: new T.Vector3(200, 200, 0) },
  sun: { value: new T.Vector3() },
}
export const sky = new T.Mesh(
  new T.SphereGeometry(160, 48, 32),
  new T.ShaderMaterial({
    uniforms,
    side: T.BackSide,
    vertexShader: `varying vec3 ray;
  void main(){ray=position; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}`,
    fragmentShader: `varying vec3 ray;uniform vec3 sun;uniform float time;
  ${noise}
  void main(){
    vec3 r=normalize(ray);
    float h=max(r.y,0.),d=distance(r,sun);
    float x=dot(r,vec3(sun.z,0.,-sun.x));
    vec3 col=mix(vec3(1.,.75,.48),vec3(.99,.48,.38),smoothstep(.0,.24,h));
    col=mix(col,vec3(.19,.28,.59),smoothstep(.13,.56,h));
    vec2 p=vec2(x*4.+time*.026,h*16.);
    float clouds=fbm(p);
    col=mix(col,mix(vec3(1.,.71,.56),vec3(.53,.36,.55),smoothstep(.53,.75,clouds)),smoothstep(.5,.57,clouds)*smoothstep(.025,.19,h));
    col+=vec3(.46,.29,.12)*exp(-4.3*d);
    col=mix(col,vec3(1.,1.,.86),1.-smoothstep(.068,.071,d));
    for(int i=0;i<3;i++){
      float k=float(i);
      float ridge=(fbm(vec2(x*(9.+k*3.),k*13.+3.))-.28)*(.32-k*.048);
      ridge*=smoothstep(.04,.48,abs(x)+k*.018);
      if(r.y<ridge-.012*k) col=mix(vec3(.77,.45,.46),vec3(.17,.21,.35),k*.4)+max(0.,.09-h)*.75;
    }
    gl_FragColor=vec4(col,1.);
  }`,
  })
)
const plane = new T.PlaneGeometry(125, 125, 380, 380)
plane.rotateX(-Math.PI / 2)
export const sea = new T.Mesh(
  plane,
  new T.ShaderMaterial({
    uniforms,
    side: T.DoubleSide,
    vertexShader: `uniform float time,crest,amp;
  varying vec3 pos; varying float foam;
  void main(){
    pos=position;
    float x=pos.x,z=pos.z;
    float a=x-crest+.27*sin(z*1.6+time);
    foam=exp(-a*a*.27)*amp;
    pos.y=.09*sin(z*1.35+time*2.+x*.42)+.07*sin(time*3.+z*.55+x*1.6)+.86*foam+.033*sin(x*3.+z*2.+time*4.);
    gl_Position=projectionMatrix*modelViewMatrix*vec4(pos,1.);
  }`,
    fragmentShader: `varying vec3 pos;varying float foam;
  uniform vec3 boat;uniform float time;uniform vec3 sun;uniform vec3 escort;
  ${noise}
  void main(){
    vec3 v=normalize(cameraPosition-pos);
    float dist=length(cameraPosition-pos);
    vec2 uv=pos.xz;
    float n=fbm(uv*vec2(1.65,4.2)+vec2(time*.48,-time*1.2));
    float b=fbm(uv*vec2(.55,1.24)+time*.35);
    vec3 normal=normalize(cross(dFdx(pos),dFdy(pos)));
    if(normal.y<0.)normal=-normal;
    normal=normalize(normal+vec3((n-.5)*.51,0.,(b-.5)*.46));
    vec3 ref=reflect(-v,normal);
    float glow=pow(max(0.,dot(ref,sun)),24.);
    vec3 col=mix(vec3(.025,.15,.26),vec3(.045,.65,.71),clamp(.24+normal.z*.55+foam*.47+(b-.5)*1.1,0.,1.));
    col=mix(col,vec3(.78,.56,.58),.56*pow(1.-clamp(dot(normal,v),0.,1.),3.));
    col+=vec3(.8,.33,.13)*glow+vec3(1.,.85,.56)*smoothstep(.77,1.,glow);
    float wake=pos.z-boat.y;
    float hull=length(vec2(pos.x-boat.x,wake*.51));
    col*=.35+.65*smoothstep(.86,1.8,hull);
    float trail=(1.-smoothstep(.1,.8,abs(abs(pos.x-boat.x)-1.-wake*.27)))*smoothstep(-1.6,.4,wake)*(1.-smoothstep(2.,11.,wake));
    float froth=boat.z*trail+.98*(1.-smoothstep(.86,1.36,hull))+.93*smoothstep(.70,1.1,foam);
    float cs=cos(escort.z),sn=sin(escort.z);
    vec2 side=mat2(cs,sn,-sn,cs)*(pos.xz-escort.xy)/.81;
    float hull2=length(side*vec2(1.,.51));
    col*=.35+.65*smoothstep(.86,1.8,hull2);
    froth+=.98*(1.-smoothstep(.86,1.36,hull2));
    froth+=boat.z*(1.-smoothstep(.1,.8,abs(abs(side.x)-1.-side.y*.27)))*smoothstep(-1.6,.4,side.y)*(1.-smoothstep(2.,11.,side.y));
    froth+=.76*(1.-smoothstep(.59,1.12,length(vec2(abs(pos.x)-3.4,pos.z-1.6))));
    col=mix(col,vec3(.87,.99,1.),smoothstep(.98,1.14,froth+n*.84));
    col+=vec3(.78,.87,.82)*smoothstep(.73,.84,n);
    col=mix(col,vec3(.92,.62,.56),smoothstep(16.,65.,dist)*.75);
    gl_FragColor=vec4(col,1.);
  }`,
  })
)

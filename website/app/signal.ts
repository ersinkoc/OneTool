import * as THREE from 'three';

// A closed trefoil. Its moving frame transports a bundle of light filaments.
class Loop extends THREE.Curve<THREE.Vector3> {
  constructor() { super(); }
  getPoint(u: number, out = new THREE.Vector3()) {
    const t = u * Math.PI * 2;
    return out.set(Math.sin(t) + 2 * Math.sin(2*t), Math.cos(t) - 2 * Math.cos(2*t), -1.25 * Math.sin(3*t));
  }
}

function strands(small: boolean) {
  const path = new Loop();
  const total = small ? 960 : 1500;
  const count = small ? 74 : 124;
  const points = path.getSpacedPoints(total);
  const { normals, binormals } = path.computeFrenetFrames(total, true);
  const positions = new Float32Array(total * count * 3);
  const params = new Float32Array(total * count * 2);
  const pos = new THREE.Vector3();
  for (let j = 0; j < count; j++) {
    const angle = j * 2.39996323;
    const seed = (j * 0.75839) % 1;
    for (let i = 0; i < total; i++) {
      const u = i / total;
      const a = angle + u * Math.PI * 4 + Math.sin(u * Math.PI * 6) * .55;
      const r = (.43 + .26 * seed + (j % 9 === 0 ? .18 : 0)) * (1 + .18 * Math.sin(6*Math.PI*u + angle));
      pos.copy(points[i]).addScaledVector(normals[i], Math.cos(a)*r).addScaledVector(binormals[i], Math.sin(a)*r);
      const k = i * count + j;
      pos.toArray(positions, k*3);
      params[2*k] = u;
      params[2*k+1] = seed;
    }
  }
  const mesh = new THREE.BufferGeometry();
  mesh.setAttribute('position', new THREE.BufferAttribute(positions, 3));
  mesh.setAttribute('strand', new THREE.BufferAttribute(params, 2));
  return mesh;
}

export function mount(canvas: HTMLCanvasElement, paused: boolean) {
  const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: false, powerPreference: 'low-power' });
  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-4, 4, 4, -4, .1, 40);
  camera.position.z = 12;
  const geometry = strands(canvas.clientWidth < 540);
  const material = new THREE.ShaderMaterial({
    transparent: true, depthWrite: false, blending: THREE.AdditiveBlending,
    uniforms: { tick: { value: 0 }, scale: { value: 1 }, unfold: { value: 0 } },
    vertexShader: `
      attribute vec2 strand;
      uniform float tick, scale, unfold;
      varying vec4 tint;
      void main(){
        float u = strand.x, seed = strand.y;
        vec3 p = position;
        p *= 1.0 + .022*sin(18.84956*u - tick*1.6);
        // Unwind the knot into one inclined orbit per tool as the hero exits.
        float phase = 6.283185 * u;
        float tilt = (floor(seed * 4.) - 1.5) * .58 + tick*.13;
        float radius = 2.85 + .34 * sin(phase*3. + seed*50.);
        vec3 orbit = radius * vec3(cos(phase), sin(phase)*cos(tilt), sin(phase)*sin(tilt));
        p = mix(p, orbit, smoothstep(seed*.12, .88 + seed*.12, unfold));
        vec4 mv = modelViewMatrix * vec4(p,1.0);
        float front = smoothstep(-14.0,-10.0,mv.z);
        float wave = .5+.5*cos(25.13274*u - tick*1.35 + seed*.85);
        float pulse = pow(wave, 6.0);
        float bead = .5+.5*cos(527.7876*u - tick*3.0 + seed*15.0);
        float strength = (.17+.58*front)*(.34+.5*wave+.34*pulse)*(.3+.7*bead);
        vec3 lime = mix(vec3(.11,.43,.13),vec3(.69,1.,.24),front);
        tint = vec4(mix(lime,vec3(.91,1.,.77),pulse*.6),strength);
        gl_PointSize = max(1.0,scale*(1.15+front*.7+seed*.8+pulse*.5));
        gl_Position = projectionMatrix*mv;
      }`,
    fragmentShader: `
      varying vec4 tint;
      void main(){
        float d = length(gl_PointCoord-.5);
        gl_FragColor = vec4(tint.rgb,tint.a*(1.-smoothstep(.08,.5,d)));
      }`,
  });
  const knot = new THREE.Points(geometry, material);
  scene.add(knot);
  let frame = 0, last = 0, time = 0, visible = true;
  let x = 0, y = 0, mx = 0, my = 0;
  let measure = true, target = 0;
  function scroll() { measure = true; }
  function draw() {
    material.uniforms.tick.value = time;
    knot.rotation.set(.16 + Math.sin(time*.32)*.27 + my, -.18 + Math.sin(time*.26)*.43 + mx, -.38 + time*.052);
    renderer.render(scene, camera);
  }
  function loop(now: number) {
    frame = requestAnimationFrame(loop);
    if (now - last < 1000 / 48) return;
    const dt = Math.min(.05, (now-last)/1000);
    time += dt;
    last = now;
    if (measure) {
      const {top, height} = canvas.getBoundingClientRect();
      target = THREE.MathUtils.clamp((86 - top) / Math.max(1, height * .59), 0, 1);
      measure = false;
    }
    const unfold = material.uniforms.unfold;
    unfold.value = THREE.MathUtils.damp(unfold.value, target, 11, dt);
    mx = THREE.MathUtils.damp(mx, x, 3.2, dt);
    my = THREE.MathUtils.damp(my, y, 3.2, dt);
    draw();
  }
  function update() {
    cancelAnimationFrame(frame);
    if (visible && !document.hidden && !paused) frame = requestAnimationFrame(loop);
  }
  function resize() {
    measure = true;
    const size = canvas.clientWidth;
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 1.75));
    renderer.setSize(size, size, false);
    material.uniforms.scale.value = renderer.domElement.width / 670;
    draw();
  }
  function move(e: PointerEvent) {
    if (e.pointerType !== 'mouse') return;
    x = (e.offsetX / canvas.clientWidth - .5) * .85;
    y = (e.offsetY / canvas.clientHeight - .5) * .72;
  }
  function reset() { x = y = 0; }
  const observer = new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; update(); });
  const sizing = new ResizeObserver(resize);
  sizing.observe(canvas); observer.observe(canvas);
  canvas.addEventListener('pointermove', move);
  canvas.addEventListener('pointerleave', reset);
  document.addEventListener('visibilitychange', update);
  window.addEventListener('scroll', scroll, {passive: true});
  resize(); update();
  return {
    pause(value: boolean) { paused = value; update(); },
    dispose() {
      cancelAnimationFrame(frame); observer.disconnect(); sizing.disconnect();
      canvas.removeEventListener('pointermove', move); canvas.removeEventListener('pointerleave', reset);
      document.removeEventListener('visibilitychange', update);
      window.removeEventListener('scroll', scroll);
      material.dispose(); geometry.dispose(); renderer.dispose();
    },
  };
}

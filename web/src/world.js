// The GLORYLAND world: Africa, Europe and Asia as one floating island over a cloud sea, in the AD FONTES look
// (fresh code; the techniques are logged in Documents/3D_GAMING_PIPELINE/PIPELINE.md). One world unit = one
// degree; x runs east, -z runs north; heights are exaggerated (1 unit per km above the sea).
import * as THREE from "three";
import CameraControls from "camera-controls";
import { CSS2DRenderer } from "three/examples/jsm/renderers/CSS2DRenderer.js";
import { EffectComposer } from "three/examples/jsm/postprocessing/EffectComposer.js";
import { RenderPass } from "three/examples/jsm/postprocessing/RenderPass.js";
import { UnrealBloomPass } from "three/examples/jsm/postprocessing/UnrealBloomPass.js";
import { BokehPass } from "three/examples/jsm/postprocessing/BokehPass.js";
import { OutputPass } from "three/examples/jsm/postprocessing/OutputPass.js";

CameraControls.install({ THREE });

/** The island's outline: an ellipse round the map's middle, in degrees. */
export const CENTRE = { lon: 65, lat: 18 };
export const RADII = { x: 92, z: 64 };
export const HEIGHT_PER_KM = 1;
const SKY = { top: 0x6fe3ff, mid: 0x37c9e6, horizon: 0xffe2a8 };
const FOG = 0xf3dfae;

export const toWorld = (lat, lon) => new THREE.Vector3(lon - CENTRE.lon, 0, -(lat - CENTRE.lat));
export const inside = (x, z, margin = 0) => (x / (RADII.x - margin)) ** 2 + (z / (RADII.z - margin)) ** 2 <= 1;

// Small seeded generator so the island looks the same on every visit.
function seeded(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const rnd = seeded(300000);

/** One flat colour per triangle (the faceted low-poly look): base colour shaded by how the face meets the light. */
export function facet(geo, colourOf, jitter = 0.07) {
  geo = geo.index ? geo.toNonIndexed() : geo;
  geo.computeVertexNormals();
  const pos = geo.attributes.position, nrm = geo.attributes.normal;
  const out = new Float32Array(pos.count * 3);
  const light = new THREE.Vector3(-0.4, 1, 0.5).normalize(), n = new THREE.Vector3(), c = new THREE.Color(), hsl = {};
  for (let i = 0; i < pos.count; i += 3) {
    n.set(nrm.getX(i), nrm.getY(i), nrm.getZ(i));
    const cx = (pos.getX(i) + pos.getX(i + 1) + pos.getX(i + 2)) / 3, cy = (pos.getY(i) + pos.getY(i + 1) + pos.getY(i + 2)) / 3, cz = (pos.getZ(i) + pos.getZ(i + 1) + pos.getZ(i + 2)) / 3;
    c.set(colourOf(cx, cy, cz));
    c.getHSL(hsl);
    const lit = Math.max(0, n.dot(light)), j = (rnd() - 0.5) * jitter;
    c.setHSL(hsl.h + j * 0.2, Math.min(1, hsl.s * 1.04), Math.min(0.93, hsl.l * (0.8 + 0.28 * lit) + j));
    for (let k = 0; k < 3; k++) out.set([c.r, c.g, c.b], (i + k) * 3);
  }
  geo.setAttribute("color", new THREE.BufferAttribute(out, 3));
  return geo;
}
export const FLAT = new THREE.MeshLambertMaterial({ vertexColors: true, flatShading: true });

/** Land colour by height above the sea (km), with a sand band at the shore. */
function landColour(km, shore) {
  if (shore && km < 0.25) return 0xffe2a8;
  if (km < 0.3) return 0x8ff0a4;
  if (km < 0.9) return 0xb6f26a;
  if (km < 1.7) return 0xffd36e;
  if (km < 2.8) return 0xffb37a;
  if (km < 3.9) return 0xff9f9f;
  return 0xfff6e6;
}

/** terrain.bin (dataprep/build_render_terrain.py) -> { rows, cols, lat0, lon0, h, kind, share }. */
export async function loadTerrain(url = "/terrain.bin") {
  const buf = await (await fetch(url)).arrayBuffer();
  const v = new DataView(buf);
  const magic = String.fromCharCode(...new Uint8Array(buf, 0, 4));
  if (magic !== "GLTR" || v.getUint16(4, true) !== 2) throw new Error("terrain.bin: unknown format");
  const rows = v.getUint16(6, true), cols = v.getUint16(8, true);
  const lat0 = v.getInt16(10, true) / 2, lon0 = v.getInt16(12, true) / 2;
  const h = new Int16Array(rows * cols), kind = new Uint8Array(rows * cols), share = new Uint8Array(rows * cols), rgb = new Uint8Array(rows * cols * 3);
  for (let i = 0, o = 14; i < rows * cols; i++, o += 7) {
    h[i] = v.getInt16(o, true);
    kind[i] = v.getUint8(o + 2);
    share[i] = v.getUint8(o + 3);
    rgb[i * 3] = v.getUint8(o + 4);
    rgb[i * 3 + 1] = v.getUint8(o + 5);
    rgb[i * 3 + 2] = v.getUint8(o + 6);
  }
  return { rows, cols, lat0, lon0, h, kind, share, rgb };
}

/** Height of the land surface at terrain cell (r, c), exactly as the land mesh draws it. */
export function surfaceY(t, seaLevel, r, c) {
  r = Math.min(t.rows - 1, Math.max(0, r));
  c = Math.min(t.cols - 1, Math.max(0, c));
  const i = r * t.cols + c;
  if (t.kind[i] !== 1) return -0.45;
  return Math.max(0.04, ((Math.max(t.h[i], seaLevel) - seaLevel) / 1000) * HEIGHT_PER_KM);
}

/** The land surface: one vertex per cell centre, two faceted triangles per square of four cells inside the outline. */
export function buildLand(t, seaLevel) {
  const { rows, cols, lat0, lon0, h, kind } = t;
  const wet = (i) => kind[i] !== 1;
  const yOf = (i) => (wet(i) ? -0.45 : Math.max(0.04, ((Math.max(h[i], seaLevel) - seaLevel) / 1000) * HEIGHT_PER_KM));
  const shoreOf = new Uint8Array(rows * cols);
  for (let r = 1; r < rows - 1; r++) for (let c = 1; c < cols - 1; c++) {
    const i = r * cols + c;
    if (!wet(i) && (wet(i - 1) || wet(i + 1) || wet(i - cols) || wet(i + cols))) shoreOf[i] = 1;
  }
  const pos = [];
  const shoreAt = new Map();
  const vtx = (r, c) => {
    const i = r * cols + c;
    const p = toWorld(lat0 + (r + 0.5) / 2, lon0 + (c + 0.5) / 2);
    p.y = yOf(i);
    return p;
  };
  for (let r = 0; r < rows - 1; r++) for (let c = 0; c < cols - 1; c++) {
    const a = vtx(r, c), b = vtx(r, c + 1), d = vtx(r + 1, c), e = vtx(r + 1, c + 1);
    if (![a, b, d, e].every((p) => inside(p.x, p.z, 0.6))) continue;
    // Skip squares that are all sea: the water surface covers them.
    const ids = [r * cols + c, r * cols + c + 1, (r + 1) * cols + c, (r + 1) * cols + c + 1];
    if (ids.every(wet)) continue;
    // Counter-clockwise seen from above (east = +x, north = -z): (a, b, e) and (a, e, d) face up.
    pos.push(a.x, a.y, a.z, b.x, b.y, b.z, e.x, e.y, e.z, a.x, a.y, a.z, e.x, e.y, e.z, d.x, d.y, d.z);
    shoreAt.set(pos.length, ids.some((i) => shoreOf[i]));
  }
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  // The real Earth's colour (NASA Blue Marble, per cell; his direction: mimic the real Earth). Real forest greens
  // are very dark under bright daylight, so lightness is lifted a little; hues stay true. Shore slopes are sand.
  const { rgb } = t;
  const col = new THREE.Color(), hsl = {};
  const realColour = (x, y, z) => {
    if (y < 0.03) return col.set(0xe8d6a8);
    const lat = -z + CENTRE.lat, lon = x + CENTRE.lon;
    const r = Math.min(rows - 1, Math.max(0, Math.floor((lat - lat0) * 2))), c = Math.min(cols - 1, Math.max(0, Math.floor((lon - lon0) * 2)));
    const i = (r * cols + c) * 3;
    // Blue Marble paints lakes (Victoria, Tanganyika) and coast pixels deep-ocean navy: draw them in the
    // island's own water colour, so great lakes read as lakes and coasts melt into the sea.
    if (rgb[i + 2] > rgb[i] * 1.3 && rgb[i + 2] > rgb[i + 1] * 1.2) return col.set(0x2fc9da);
    col.setRGB(rgb[i] / 255, rgb[i + 1] / 255, rgb[i + 2] / 255, THREE.SRGBColorSpace);
    col.getHSL(hsl);
    return col.setHSL(hsl.h, Math.min(1, hsl.s * 1.08), 0.1 + hsl.l * 0.9);
  };
  const g = facet(geo, realColour, 0.05);
  const m = new THREE.Mesh(g, FLAT);
  m.receiveShadow = true;
  m.castShadow = true;
  return m;
}

/** The sea on top of the island: a faceted ellipse of shallow, bright water. */
function buildWater() {
  const geo = new THREE.CircleGeometry(1, 96, 0, Math.PI * 2);
  geo.rotateX(-Math.PI / 2);
  geo.scale(RADII.x - 0.3, 1, RADII.z - 0.3);
  const mat = new THREE.MeshPhongMaterial({ color: 0x22c6da, emissive: 0x08899a, emissiveIntensity: 0.3, specular: 0xffffff, shininess: 70, flatShading: true });
  const m = new THREE.Mesh(geo, mat);
  m.position.y = -0.02;
  m.receiveShadow = true;
  return m;
}

/** The island's underside: an earth band under the rim, then rock strata tapering to a point (AD FONTES' islands). */
function buildUnderside() {
  const g = new THREE.Group();
  const seg = 40;
  const jag = Array.from({ length: seg }, () => 0.94 + rnd() * 0.1);
  const shape = (geo, amt) => {
    const p = geo.attributes.position;
    for (let i = 0; i < p.count; i++) {
      const x = p.getX(i), z = p.getZ(i), a = (Math.atan2(z, x) + Math.PI * 2) % (Math.PI * 2);
      const k = jag[Math.round((a / (Math.PI * 2)) * seg) % seg];
      p.setX(i, x * (1 + (k - 1) * amt));
      p.setZ(i, z * (1 + (k - 1) * amt));
    }
  };
  const layer = (rTop, rBot, y, h, colour, amt) => {
    const geo = new THREE.CylinderGeometry(rTop, Math.max(0.001, rBot), h, seg, 3, true);
    geo.translate(0, y - h / 2, 0);
    shape(geo, amt);
    geo.scale(RADII.x, 1, RADII.z);
    const m = new THREE.Mesh(facet(geo, () => colour, 0.12), FLAT);
    g.add(m);
  };
  layer(1.0, 0.985, -0.4, 3.2, 0xffe0b0, 0.3);
  layer(0.985, 0.8, -3.6, 9, 0xffb37a, 0.9);
  layer(0.8, 0.5, -12.6, 13, 0xff8f8f, 1.1);
  layer(0.5, 0.2, -25.6, 15, 0xc9a2ff, 1.3);
  layer(0.2, 0.0, -40.6, 14, 0xa98ae8, 1.5);
  // Crystals hanging under the island.
  for (let i = 0; i < 26; i++) {
    const a = rnd() * Math.PI * 2, rr = 0.15 + rnd() * 0.55;
    const s = 1.5 + rnd() * 3;
    const geo = new THREE.OctahedronGeometry(s, 0);
    geo.scale(1, 2.2, 1);
    const m = new THREE.Mesh(facet(geo, () => [0xffffff, 0xbff8ff, 0xffd6f0, 0xd9c8ff][i % 4], 0.1), FLAT);
    m.position.set(Math.cos(a) * RADII.x * rr, -18 - rnd() * 28 * (1 - rr), Math.sin(a) * RADII.z * rr);
    g.add(m);
  }
  return g;
}

const fallUniforms = { uTime: { value: 0 } };
const fallMat = new THREE.ShaderMaterial({
  uniforms: fallUniforms,
  transparent: true,
  depthWrite: false,
  side: THREE.DoubleSide,
  vertexShader: `varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.0); }`,
  fragmentShader: `uniform float uTime; varying vec2 vUv;
    void main(){
      float streak = 0.55 + 0.45 * sin(vUv.x * 40.0 + sin(vUv.x * 7.0) * 2.0);
      float flow = 0.6 + 0.4 * sin((vUv.y + uTime * 0.9) * 26.0 + vUv.x * 9.0);
      float fade = smoothstep(0.0, 0.08, vUv.y) * smoothstep(1.0, 0.55, 1.0 - vUv.y);
      float edge = smoothstep(0.0, 0.12, vUv.x) * smoothstep(1.0, 0.88, vUv.x);
      vec3 c = mix(vec3(0.62, 0.95, 1.0), vec3(1.0), streak * flow * 0.6);
      gl_FragColor = vec4(c, 0.78 * fade * edge * (1.0 - vUv.y * 0.75));
    }`,
});

/** The ocean pouring off the rim of the world. */
function buildFalls() {
  const g = new THREE.Group();
  for (let i = 0; i < 9; i++) {
    const a = (i / 9) * Math.PI * 2 + rnd() * 0.3;
    const w = 6 + rnd() * 6, hgt = 36 + rnd() * 20;
    const geo = new THREE.PlaneGeometry(w, hgt, 1, 16);
    const p = geo.attributes.position;
    for (let k = 0; k < p.count; k++) {
      const t = (hgt / 2 - p.getY(k)) / hgt;
      p.setZ(k, t * t * w * 1.6);
    }
    geo.translate(0, -hgt / 2, 0);
    const m = new THREE.Mesh(geo, fallMat);
    const x = Math.cos(a) * RADII.x * 0.995, z = Math.sin(a) * RADII.z * 0.995;
    m.position.set(x, -0.1, z);
    m.lookAt(x * 2, -0.1, z * 2);
    g.add(m);
  }
  return g;
}

export async function startWorld(canvas, platesEl, opts = {}) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, preserveDrawingBuffer: !!opts.stills });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.1;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;
  const labels = new CSS2DRenderer({ element: platesEl });

  const scene = new THREE.Scene();
  scene.fog = new THREE.Fog(FOG, 420, 1500);
  const camera = new THREE.PerspectiveCamera(42, 1, 0.5, 2400);

  const sky = new THREE.Mesh(
    new THREE.SphereGeometry(1800, 32, 16),
    new THREE.ShaderMaterial({
      side: THREE.BackSide,
      depthWrite: false,
      fog: false,
      uniforms: { top: { value: new THREE.Color(SKY.top) }, mid: { value: new THREE.Color(SKY.mid) }, hor: { value: new THREE.Color(SKY.horizon) }, sun: { value: new THREE.Vector3(-0.5, 0.35, -0.8).normalize() } },
      vertexShader: `varying vec3 vP; void main(){ vP = normalize(position); gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.0); }`,
      fragmentShader: `uniform vec3 top, mid, hor, sun; varying vec3 vP;
        void main(){
          float y = vP.y;
          vec3 c = mix(hor, mid, smoothstep(-0.05, 0.25, y));
          c = mix(c, top, smoothstep(0.25, 0.8, y));
          float s = max(0.0, dot(vP, sun));
          c += vec3(1.0, 0.85, 0.55) * (pow(s, 24.0) * 0.9 + pow(s, 4.0) * 0.25);
          gl_FragColor = vec4(min(c, vec3(0.98)), 1.0);
        }`,
    }),
  );
  scene.add(sky);
  scene.add(new THREE.HemisphereLight(0xdff9ff, 0xffc7a0, 1.55));
  const sun = new THREE.DirectionalLight(0xfff0d0, 2.3);
  sun.position.set(-90, 140, 70);
  sun.castShadow = true;
  sun.shadow.mapSize.set(4096, 4096);
  Object.assign(sun.shadow.camera, { left: -110, right: 110, top: 90, bottom: -90, near: 10, far: 400 });
  sun.shadow.bias = -0.0006;
  sun.shadow.normalBias = 0.05;
  scene.add(sun);

  // The cloud sea far below, and clouds drifting under the island.
  const seaGeo = new THREE.PlaneGeometry(4000, 4000, 120, 120);
  seaGeo.rotateX(-Math.PI / 2);
  const seaBase = seaGeo.attributes.position.array.slice();
  const cloudSea = new THREE.Mesh(seaGeo, new THREE.MeshPhongMaterial({ color: 0x10b8cc, flatShading: true, emissive: 0x05606e, emissiveIntensity: 0.3, specular: 0x9fc4d0, shininess: 30 }));
  cloudSea.position.y = -95;
  scene.add(cloudSea);
  const puff = new THREE.MeshLambertMaterial({ color: 0xf2fbff, emissive: 0xd8f6ff, emissiveIntensity: 0.28, flatShading: true, transparent: true, opacity: 0.88 });
  const clouds = new THREE.Group();
  for (let i = 0; i < 150; i++) {
    const p = new THREE.Mesh(new THREE.IcosahedronGeometry(5 + rnd() * 9, 1), puff);
    const a = rnd() * Math.PI * 2, rr = 0.6 + rnd() * 2.2;
    p.position.set(Math.cos(a) * RADII.x * rr, -70 - rnd() * 22, Math.sin(a) * RADII.z * rr);
    p.scale.y = 0.55;
    clouds.add(p);
  }
  scene.add(clouds);
  const moteGeo = new THREE.BufferGeometry();
  const mp = new Float32Array(900 * 3);
  for (let i = 0; i < 900; i++) mp.set([(rnd() - 0.5) * 320, -30 + rnd() * 90, (rnd() - 0.5) * 240], i * 3);
  moteGeo.setAttribute("position", new THREE.BufferAttribute(mp, 3));
  // Soft round motes (a hard square point read as a glitch in close-ups).
  const dot = document.createElement("canvas");
  dot.width = dot.height = 32;
  const dg = dot.getContext("2d"), grad = dg.createRadialGradient(16, 16, 0, 16, 16, 16);
  grad.addColorStop(0, "rgba(255,250,220,1)");
  grad.addColorStop(1, "rgba(255,250,220,0)");
  dg.fillStyle = grad;
  dg.fillRect(0, 0, 32, 32);
  const motes = new THREE.Points(moteGeo, new THREE.PointsMaterial({ map: new THREE.CanvasTexture(dot), color: 0xfff6c8, size: 0.6, transparent: true, opacity: 0.85, depthWrite: false }));
  scene.add(motes);

  // The island itself.
  const island = new THREE.Group();
  scene.add(island);
  const terrain = await loadTerrain(opts.terrainUrl);
  const seaLevel = opts.seaLevel ?? -42.88;
  const land = buildLand(terrain, seaLevel);
  island.add(land);
  island.add(buildWater());
  island.add(buildUnderside());
  island.add(buildFalls());

  // Camera: low, lots of sky (floating, not a map).
  const controls = new CameraControls(camera, renderer.domElement);
  controls.smoothTime = 0.45;
  controls.draggingSmoothTime = 0.18;
  controls.dollyToCursor = true;
  controls.minDistance = 4;
  controls.maxDistance = 420;
  controls.maxPolarAngle = Math.PI * 0.47;
  controls.minPolarAngle = Math.PI * 0.08;
  controls.polarRotateSpeed = -1;
  controls.mouseButtons.left = CameraControls.ACTION.ROTATE;
  controls.mouseButtons.right = CameraControls.ACTION.TRUCK;
  controls.touches.two = CameraControls.ACTION.TOUCH_DOLLY_TRUCK;
  const HOME = { pos: [-34, 40, 190], target: [0, -12, 0] };
  controls.setLookAt(...HOME.pos, ...HOME.target, false);

  let lastInput = performance.now(), flying = null;
  for (const ev of ["pointerdown", "wheel", "touchstart", "keydown"]) window.addEventListener(ev, () => (lastInput = performance.now()), { passive: true });
  function flyTo(lat, lon, dist = 14) {
    const p = toWorld(lat, lon);
    p.y = 1;
    const dir = new THREE.Vector3().subVectors(camera.position, p).setY(0).normalize();
    const dest = p.clone().addScaledVector(dir, dist).setY(p.y + dist * 0.45);
    controls.setLookAt(dest.x, dest.y, dest.z, p.x, p.y, p.z, true);
    flying = { t0: performance.now(), dur: 1400 };
    lastInput = performance.now();
  }
  function home() {
    controls.setLookAt(...HOME.pos, ...HOME.target, true);
    flying = { t0: performance.now(), dur: 1400 };
  }

  let composer = null, bokeh = null;
  const lowPower = !opts.stills && (matchMedia("(pointer: coarse)").matches || innerWidth < 900);
  if (!lowPower) {
    composer = new EffectComposer(renderer);
    composer.addPass(new RenderPass(scene, camera));
    bokeh = new BokehPass(scene, camera, { focus: 150, aperture: 0.000006, maxblur: 0.003 });
    composer.addPass(bokeh);
    composer.addPass(new UnrealBloomPass(new THREE.Vector2(256, 256), 0.4, 0.35, 1.05));
    composer.addPass(new OutputPass());
  }

  function resize() {
    const w = canvas.clientWidth, hh = canvas.clientHeight;
    renderer.setSize(w, hh, false);
    labels.setSize(w, hh);
    composer?.setSize(w, hh);
    camera.aspect = w / hh;
    camera.updateProjectionMatrix();
  }
  window.addEventListener("resize", resize);
  resize();

  const clock = new THREE.Clock();
  const hooks = [];
  let prevAz = controls.azimuthAngle, bank = 0;
  const baseFov = 42;
  function frame() {
    const dt = Math.min(0.05, clock.getDelta()), t = clock.elapsedTime;
    if (performance.now() - lastInput > 20000 && !flying) controls.rotate(dt * 0.03, 0, false);
    controls.update(dt);
    if (flying) {
      const k = Math.min(1, (performance.now() - flying.t0) / flying.dur);
      camera.fov = baseFov + Math.sin(k * Math.PI) * 12;
      camera.updateProjectionMatrix();
      if (k >= 1) flying = null;
    }
    const azVel = (controls.azimuthAngle - prevAz) / Math.max(dt, 1e-3);
    prevAz = controls.azimuthAngle;
    bank += (THREE.MathUtils.clamp(-azVel * 0.05, -0.08, 0.08) - bank) * Math.min(1, dt * 3);
    camera.position.y += Math.sin(t * 0.55) * 0.12;
    camera.rotateZ(bank + Math.sin(t * 0.31) * 0.003);
    island.position.y = Math.sin(t * 0.35) * 0.6;
    fallUniforms.uTime.value = t;
    const sp = cloudSea.geometry.attributes.position;
    for (let i = 0; i < sp.count; i++) sp.setY(i, Math.sin(seaBase[i * 3] * 0.02 + t * 0.5) * 2 + Math.cos(seaBase[i * 3 + 2] * 0.018 + t * 0.35) * 2);
    sp.needsUpdate = true;
    clouds.rotation.y = t * 0.004;
    motes.rotation.y = t * 0.006;
    for (const h of hooks) h(t, dt);
    if (bokeh) bokeh.uniforms.focus.value = controls.distance;
    if (composer) composer.render(); else renderer.render(scene, camera);
    labels.render(scene, camera);
    requestAnimationFrame(frame);
  }
  frame();
  // The drawn ground's height at (x, z) in the island's own space (a ray straight down onto the land mesh).
  const down = new THREE.Raycaster(), from = new THREE.Vector3(), dir = new THREE.Vector3(0, -1, 0);
  function groundY(x, z) {
    island.updateMatrixWorld(true);
    from.set(x, 60, z).applyMatrix4(island.matrixWorld);
    down.set(from, dir);
    const hit = down.intersectObject(land, false)[0];
    return hit ? island.worldToLocal(hit.point.clone()).y : 0.04;
  }
  /** Look at a point on the island from a little above and to the south, `dist` away. */
  function lookAt(local, dist) {
    const p = local.clone().applyMatrix4(island.matrixWorld);
    controls.setLookAt(p.x - dist * 0.2, p.y + dist * 0.75, p.z + dist * 0.7, p.x, p.y + 0.3, p.z, true);
    flying = { t0: performance.now(), dur: 1400 };
    lastInput = performance.now();
  }
  return { scene, camera, controls, island, land, terrain, flyTo, lookAt, groundY, home, onFrame: (f) => hooks.push(f), toWorld, seaLevel };
}

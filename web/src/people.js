// The peoples on the island: tinted land, a beacon at each home, a glass name plate, the leader's latest line,
// and up close the leader and two followers (Quaternius CC0 GLB figures, see public/citizens/CREDITS.txt).
import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "three/examples/jsm/libs/meshopt_decoder.module.js";
import { clone as cloneSkinned } from "three/examples/jsm/utils/SkeletonUtils.js";
import { CSS2DObject } from "three/examples/jsm/renderers/CSS2DRenderer.js";
import { surfaceY } from "./world.js";

/** Who each start people is, in a few words (sources/START_STATE.md). */
export const SITE_LABEL = {
  sapiens_north: "early sapiens · Jebel Irhoud",
  sapiens_east: "early sapiens · Olorgesailie",
  sapiens_south: "early sapiens · Florisbad",
  kabwe: "Kabwe people · Broken Hill",
  naledi: "Homo naledi · Rising Star",
  neanderthal_early: "early Neanderthals · Steinheim",
  qesem: "Qesem Cave people · Levant",
  east_asia: "Hualongdong people · China",
  java_erectus: "Homo erectus · Java",
  flores: "Flores people · Mata Menge",
  luzon: "Kalinga people · Luzon",
};

export const COLOURS = [0xff4fa3, 0xffc93c, 0x19d3c5, 0x8a5cff, 0xff7a3c, 0x2fa8ff, 0x5ee05e, 0xff3d6e, 0xb8f24a, 0xc77dff, 0x00c2a8, 0xffa8d8, 0xffe14d, 0x6c8cff, 0xff9966, 0x3de0ff];
export const colourOf = (id) => COLOURS[id % COLOURS.length];

/** A law cell (0.5 degree grid, row 0 at the south pole, column 0 at 180 W) -> its centre. */
export function cellLatLon(cell) {
  const row = Math.floor(cell / 720), col = cell % 720;
  return { lat: -90 + (row + 0.5) / 2, lon: -180 + (col + 0.5) / 2 };
}

/** Skin tones by home region (deep browns in Africa to lighter in Europe): a public, plain rule for the slice. */
function skinFor(lat, lon, id) {
  const pick = (list) => list[id % list.length];
  if (lat < 22 && lon < 52) return pick([0x4a2c1a, 0x5a3622, 0x6b4129]);
  if (lat < 38 && lon < 60) return pick([0x8a5a3a, 0x9a6844]);
  if (lat >= 38 && lon < 60) return pick([0xc89474, 0xb98262]);
  if (lat > 15 && lon >= 95) return pick([0xb78358, 0xa8754c]);
  return pick([0x7a4c30, 0x8a5838]);
}
const HIDES = [0x8a5a36, 0x9c6b3f, 0x6e4a2e, 0xa8784a, 0x7b5a3c];

// ---- figures: outfit + head + hair rebound onto one skeleton by bone name (technique from the 3D pipeline) ----

let kitPromise = null;
function loadKit() {
  kitPromise ??= (async () => {
    const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder);
    const load = (n) => loader.loadAsync(`/citizens/${n}.glb`);
    const names = ["anims", "male_peasant", "female_peasant", "head_male", "head_female", "hair_long", "hair_buzzed", "hair_beard", "hair_buns", "eyebrows_regular", "eyebrows_female"];
    const G = Object.fromEntries(await Promise.all(names.map(async (n) => [n, await load(n)])));
    const clips = Object.fromEntries(G.anims.animations.map((a) => [a.name, a]));
    const neck = {};
    for (const g of ["male", "female"]) {
      const s = G[`head_${g}`].scene;
      s.updateMatrixWorld(true);
      let y = 1.5;
      s.traverse((o) => { if (o.isBone && o.name === "neck_01") y = new THREE.Vector3().setFromMatrixPosition(o.matrixWorld).y; });
      neck[g] = y;
    }
    return { G, clips, neck };
  })();
  return kitPromise;
}

/** A material that recolours (tint) and/or keeps only what is above `cut` in bind pose (the base body's head). */
function patched(mat, { tint, cut, skin }) {
  const m = mat.clone();
  m.onBeforeCompile = (sh) => {
    sh.vertexShader = "varying vec3 vBindPos;\n" + sh.vertexShader.replace("#include <begin_vertex>", "#include <begin_vertex>\n vBindPos = position;");
    let head = "varying vec3 vBindPos;\n", body = "";
    if (cut != null) {
      sh.uniforms.uCut = { value: cut };
      head += "uniform float uCut;\n";
      sh.fragmentShader = sh.fragmentShader.replace("void main() {", "void main() {\n if (vBindPos.y < uCut) discard;");
    }
    if (tint != null) {
      sh.uniforms.uTint = { value: new THREE.Color(tint) };
      head += "uniform vec3 uTint;\n";
      body += "\n float lum = dot(diffuseColor.rgb, vec3(0.299, 0.587, 0.114)); diffuseColor.rgb = uTint * (0.55 + lum * 0.9);";
    }
    if (skin != null) {
      sh.uniforms.uSkin = { value: new THREE.Color(skin) };
      head += "uniform vec3 uSkin;\n";
      body += "\n vec3 rel = clamp(diffuseColor.rgb / vec3(0.397, 0.168, 0.080), 0.4, 1.5); rel = mix(vec3(dot(rel, vec3(0.3333))), rel, 0.35); diffuseColor.rgb = uSkin * rel;";
    }
    sh.fragmentShader = head + sh.fragmentShader.replace("#include <map_fragment>", "#include <map_fragment>" + body);
  };
  m.customProgramCacheKey = () => `gl|${cut != null}|${tint != null}|${skin != null}`;
  return m;
}

function rebind(root, gltf, fix) {
  const bones = {};
  root.traverse((o) => { if (o.isBone) bones[o.name] = o; });
  const list = [];
  gltf.scene.traverse((o) => { if (o.isSkinnedMesh) list.push(o); });
  for (const src of list) {
    const m = src.clone();
    const mat = fix(m);
    if (!mat) continue;
    m.material = mat;
    root.add(m);
    m.bind(new THREE.Skeleton(src.skeleton.bones.map((b) => bones[b.name]), src.skeleton.boneInverses), src.bindMatrix);
  }
}

async function makeFigure({ female, skin, cloth, hair, hairTint }) {
  const kit = await loadKit();
  const g = female ? "female" : "male";
  const root = cloneSkinned(kit.G[`${g}_peasant`].scene);
  const skinCol = new THREE.Color(skin);
  rebind(root, kit.G[`head_${g}`], (m) => {
    const n = m.material.name || "";
    if (/^MI_Hair/.test(n)) return null;
    if (/^MI_Eye/.test(n)) return m.material;
    if (m.geometry.attributes.position.count > 3000) return patched(m.material, { cut: kit.neck[g] - 0.02, skin: skinCol });
    return m.material;
  });
  for (const h of [...hair, female ? "eyebrows_female" : "eyebrows_regular"]) rebind(root, kit.G[h], (m) => patched(m.material, { tint: hairTint }));
  root.traverse((o) => {
    if (!o.isMesh || o.material?.customProgramCacheKey?.().startsWith("gl|")) return;
    o.castShadow = true;
    o.frustumCulled = false;
    const n = o.material?.name || "";
    if (/^MI_Regular/.test(n)) o.material = patched(o.material, { skin: skinCol });
    else if (/Body|Arms|Legs|Belt/.test(o.name)) o.material = patched(o.material, { tint: cloth });
  });
  const mixer = new THREE.AnimationMixer(root);
  const play = (name) => { const c = kit.clips[name]; if (c) mixer.clipAction(c).reset().play(); };
  return { root, mixer, play };
}

// ---- the layer ----

export function createPeople(world, { onSelect } = {}) {
  const { scene, island, terrain, seaLevel, camera, controls } = world;
  const group = new THREE.Group();
  island.add(group);
  const byId = new Map();

  // Law cells and terrain cells share the 0.5 degree lattice: terrain (r, c) of a cell centre.
  const rcOf = (lat, lon) => [Math.round((lat - terrain.lat0) * 2 - 0.5), Math.round((lon - terrain.lon0) * 2 - 0.5)];
  const groundAt = (lat, lon) => surfaceY(terrain, seaLevel, ...rcOf(lat, lon));
  const place = (lat, lon) => world.toWorld(lat, lon).setY(groundAt(lat, lon));

  /** A people's land, draped on the terrain: per cell, eight triangles from its centre to the edge midpoints and
   *  the corners shared with its neighbours (the land mesh's own heights), drawn just above the land. */
  function territoryMesh(cells, colour) {
    const pos = [];
    const P = (r, c) => world.toWorld(terrain.lat0 + (r + 0.5) / 2, terrain.lon0 + (c + 0.5) / 2).setY(surfaceY(terrain, seaLevel, r, c));
    for (const cell of cells) {
      const { lat, lon } = cellLatLon(cell);
      const [r, c] = rcOf(lat, lon);
      const C = P(r, c);
      const ring = [[0, 1], [1, 1], [1, 0], [1, -1], [0, -1], [-1, -1], [-1, 0], [-1, 1]].map(([dr, dc]) => {
        if (dr === 0 || dc === 0) return C.clone().lerp(P(r + dr, c + dc), 0.5);
        return C.clone().add(P(r + dr, c)).add(P(r, c + dc)).add(P(r + dr, c + dc)).multiplyScalar(0.25);
      });
      for (let k = 0; k < 8; k++) {
        const a = ring[k], b = ring[(k + 1) % 8];
        pos.push(C.x, C.y + 0.05, C.z, b.x, b.y + 0.05, b.z, a.x, a.y + 0.05, a.z);
      }
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    const mat = new THREE.MeshBasicMaterial({ color: colour, transparent: true, opacity: 0.5, depthWrite: false, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 });
    return new THREE.Mesh(geo, mat);
  }

  function beacon(colour) {
    const c = new THREE.Color(colour).multiplyScalar(2.2); // above 1: it blooms
    const geo = new THREE.CylinderGeometry(0.025, 0.07, 7, 8, 1, true);
    geo.translate(0, 3.5, 0);
    const mat = new THREE.ShaderMaterial({
      transparent: true,
      depthWrite: false,
      uniforms: { uCol: { value: c }, uFade: { value: 1 } },
      vertexShader: `varying float vY; void main(){ vY = position.y / 7.0; gl_Position = projectionMatrix * modelViewMatrix * vec4(position,1.0); }`,
      fragmentShader: `uniform vec3 uCol; uniform float uFade; varying float vY; void main(){ gl_FragColor = vec4(uCol, (1.0 - vY) * 0.85 * uFade); }`,
    });
    const g = new THREE.Group();
    g.add(new THREE.Mesh(geo, mat));
    const orb = new THREE.Mesh(new THREE.SphereGeometry(0.1, 14, 10), new THREE.MeshBasicMaterial({ color: c }));
    orb.position.y = 0.3;
    g.add(orb);
    return g;
  }

  function plate(p, leader) {
    const el = document.createElement("button");
    el.className = "gl-plate";
    el.innerHTML = "<b></b><span></span><i></i>";
    el.addEventListener("click", () => select(p.id));
    const bubble = document.createElement("div");
    bubble.className = "gl-bubble";
    bubble.hidden = true;
    el.append(bubble);
    return { el, bubble };
  }

  function label(p, leaders) {
    const l = leaders[p.id];
    if (p.site && SITE_LABEL[p.site]) return SITE_LABEL[p.site];
    const parent = l?.parent != null ? leaders[l.parent]?.name : null;
    const from = parent ? `split from ${parent}'s people` : "split from another people";
    return l?.name ? from : `${from} · leader named next update`;
  }

  // Island-local x, z of a law cell's centre.
  const xz = (cell) => { const { lat, lon } = cellLatLon(cell); const v = world.toWorld(lat, lon); return [v.x, v.z]; };

  // Tree materials shared by every camp: they turn see-through as the camera comes close, so trees never hide people.
  const TREE = {
    trunk: new THREE.MeshLambertMaterial({ color: 0x5b4030, flatShading: true, transparent: true }),
    leafDark: new THREE.MeshLambertMaterial({ color: 0x2f6b2a, flatShading: true, transparent: true }),
    leafDry: new THREE.MeshLambertMaterial({ color: 0x6f7d34, flatShading: true, transparent: true }),
    shrubM: new THREE.MeshLambertMaterial({ color: 0x5d7a35, flatShading: true, transparent: true }),
  };

  // Small seeded numbers per people, so a camp looks the same on every visit.
  const seededRnd = (seed) => { let x = seed * 9301 + 49297; return () => ((x = (x * 9301 + 49297) % 233280) / 233280); };
  const S = 0.22; // a person is about 0.4 units tall (half a degree is one cell)

  /** Trees, bushes and rocks round a camp, chosen by the land's real colour (Blue Marble): forest where it is
   *  green, open savanna (flat-topped trees, shrubs) where it is dry, rocks everywhere. Instanced: cheap to draw. */
  function vegetation(cx, cz, seed, homes) {
    const r = seededRnd(seed);
    const g = new THREE.Group();
    const { trunk, leafDark, leafDry, shrubM } = TREE;
    const rockM = new THREE.MeshLambertMaterial({ color: 0x8c8274, flatShading: true });
    const kinds = {
      trunk: new THREE.CylinderGeometry(0.025, 0.04, 0.5, 5).translate(0, 0.25, 0),
      crown: new THREE.IcosahedronGeometry(0.26, 0).translate(0, 0.62, 0),
      flat: new THREE.CylinderGeometry(0.34, 0.2, 0.1, 7).translate(0, 0.52, 0),
      shrub: new THREE.IcosahedronGeometry(0.11, 0).translate(0, 0.07, 0),
      rock: new THREE.DodecahedronGeometry(0.07, 0),
    };
    const lists = { forest: [], savanna: [], shrub: [], rock: [] };
    const m = new THREE.Matrix4(), q = new THREE.Quaternion(), sc = new THREE.Vector3(), pos = new THREE.Vector3();
    for (let i = 0; i < 190; i++) {
      // A clearing round the camp (no tree within 1.2 units), then the land's own cover out to ~4.4 units.
      const ang = r() * Math.PI * 2, rad = 1.2 + Math.sqrt(r()) * 3.2;
      const x = cx + Math.cos(ang) * rad, z = cz + Math.sin(ang) * rad;
      const y = world.heightAt(x, z);
      if (y < 0.05) continue; // no trees in the sea
      if (homes.some(([hx, hz]) => Math.hypot(x - hx, z - hz) < 1.3)) continue; // every people keeps its clearing
      const lat = -z + 18, lon = x + 65;
      const tr = Math.round((lat - terrain.lat0) * 2 - 0.5), tc = Math.round((lon - terrain.lon0) * 2 - 0.5);
      const k = (tr * terrain.cols + tc) * 3;
      const [R, G, B] = [terrain.rgb[k], terrain.rgb[k + 1], terrain.rgb[k + 2]];
      const green = G / Math.max(1, R + G + B), bright = (R + G + B) / 3;
      const kind = green > 0.4 && bright < 120 ? (r() < 0.8 ? "forest" : "shrub") : bright > 170 ? (r() < 0.85 ? "rock" : "shrub") : r() < 0.35 ? "savanna" : r() < 0.75 ? "shrub" : "rock";
      const s = kind === "forest" || kind === "savanna" ? 0.5 + r() * 0.35 : 0.7 + r() * 0.6;
      lists[kind].push(m.compose(pos.set(x, y, z), q.setFromAxisAngle(new THREE.Vector3(0, 1, 0), r() * 6.28), sc.set(s, s * (0.8 + r() * 0.5), s)).clone());
    }
    const inst = (geo, mat, mats) => {
      if (!mats.length) return;
      const im = new THREE.InstancedMesh(geo, mat, mats.length);
      mats.forEach((mm, i) => im.setMatrixAt(i, mm));
      im.castShadow = true;
      g.add(im);
    };
    inst(kinds.trunk, trunk, [...lists.forest, ...lists.savanna]);
    inst(kinds.crown, leafDark, lists.forest);
    inst(kinds.flat, leafDry, lists.savanna);
    inst(kinds.shrub, shrubM, lists.shrub);
    inst(kinds.rock, rockM, lists.rock);
    return g;
  }

  /** A shelter of leaning branches with a hide drying beside it (no fire: skills, fire among them, are not modelled
   *  yet, so no people is shown with fire until the skills law says they have it). */
  function shelter() {
    const g = new THREE.Group();
    const wood = new THREE.MeshLambertMaterial({ color: 0x6b4c34, flatShading: true });
    for (let i = 0; i < 7; i++) {
      const pole = new THREE.Mesh(new THREE.CylinderGeometry(0.008, 0.012, 0.42, 4), wood);
      const a = (i / 7) * Math.PI * 1.3 - 0.6;
      pole.position.set(Math.cos(a) * 0.12, 0.17, Math.sin(a) * 0.12);
      pole.rotation.set(Math.sin(a) * 0.55, 0, -Math.cos(a) * 0.55);
      g.add(pole);
    }
    const hide = new THREE.Mesh(new THREE.PlaneGeometry(0.16, 0.11), new THREE.MeshLambertMaterial({ color: 0xa47a52, side: THREE.DoubleSide }));
    hide.position.set(0.26, 0.12, 0.05);
    g.add(hide);
    return g;
  }

  /** The camp, built the first time the camera comes near. People spread over the land round home, each doing
   *  something: the leader talks, two sit and talk by the shelter, one knaps stone at a rock, two gather, one drags
   *  a load, two hunters run a wide loop, three carry where the leader's last choice sent them (EXPAND: to the new
   *  land and back; SPLIT: off to the new people's home; HOLD: foraging across their own land). */
  async function addCamp(entry, p, home) {
    const { lat, lon } = home;
    const skin = skinFor(lat, lon, p.id);
    const [hx, hz] = xz(p.home);
    const g = new THREE.Group();
    // Peoples born of a split live one cell (0.5 units) apart: each camp shrinks to the space it has and leans away
    // from its nearest neighbour.
    const homes = [...byId.values()].filter((o) => o !== entry && o.homeCell != null).map((o) => xz(o.homeCell));
    let near = null, nd = Infinity;
    for (const h of homes) { const d = Math.hypot(h[0] - hx, h[1] - hz); if (d < nd) { nd = d; near = h; } }
    const k = Math.max(0.3, Math.min(1, (nd - 0.15) / 1.6));
    entry.spread = k;
    const away = near ? [(hx - near[0]) / (nd || 1), (hz - near[1]) / (nd || 1)] : [0.83, 0.55];
    const cx = hx + away[0] * 0.5 * k, cz = hz + away[1] * 0.5 * k;
    entry.center = new THREE.Vector3(cx, world.heightAt(cx, cz), cz);
    g.add(vegetation(cx, cz, p.id + 1, [[cx, cz], ...homes]));
    const sh = shelter();
    sh.position.copy(entry.center);
    g.add(sh);
    const jobs = [
      { at: [0.25, 0.1], face: -1.4, play: "Idle_Talking_Loop", female: p.id % 2 === 0 },
      { at: [-0.18, 0.2], face: 1.2, play: "Sitting_Talking_Loop", female: true },
      { at: [0.05, 0.32], face: 2.8, play: "Sitting_Idle_Loop", female: false },
      { at: [0.9, -0.55], face: 0.5, play: "Fixing_Kneeling", female: false },
      { at: [-1.1, 0.7], face: 2.0, play: "Crouch_Idle_Loop", female: true },
      { at: [-0.7, 1.25], face: -2.2, play: "PickUp_Table", female: true },
      { at: [1.2, 0.95], face: 3.6, play: "Push_Loop", female: false },
      { at: [-0.4, -0.9], face: 0.9, play: "Interact", female: true },
    ];
    for (const [k, j] of jobs.entries()) {
      const hair = j.female ? (k % 2 ? ["hair_buns"] : ["hair_long"]) : k % 2 ? ["hair_buzzed", "hair_beard"] : ["hair_buzzed"];
      const f = await makeFigure({ female: j.female, skin, cloth: HIDES[(p.id + k) % HIDES.length], hair, hairTint: 0x1e1612 });
      f.root.scale.setScalar(S);
      const x = cx + j.at[0] * k, z = cz + j.at[1] * k;
      f.root.position.set(x, world.heightAt(x, z), z);
      f.root.rotation.y = j.face;
      f.play(j.play);
      g.add(f.root);
      entry.mixers.push(f.mixer);
    }
    entry.walkers = [];
    for (let k = 0; k < 3; k++) {
      const f = await makeFigure({ female: k === 1, skin, cloth: HIDES[(p.id + k + 2) % HIDES.length], hair: k === 1 ? ["hair_long"] : ["hair_buzzed"], hairTint: 0x1e1612 });
      f.root.scale.setScalar(S);
      f.play("Walk_Loop");
      g.add(f.root);
      entry.mixers.push(f.mixer);
      entry.walkers.push({ root: f.root, t: k * 0.33 });
    }
    entry.hunters = [];
    for (let k = 0; k < 2; k++) {
      const f = await makeFigure({ female: false, skin, cloth: HIDES[(p.id + k + 4) % HIDES.length], hair: ["hair_buzzed"], hairTint: 0x1e1612 });
      f.root.scale.setScalar(S);
      f.play("Jog_Fwd_Loop");
      g.add(f.root);
      entry.mixers.push(f.mixer);
      entry.hunters.push({ root: f.root, a: k * 0.25 });
    }
    entry.figures = g;
    group.add(g);
    plan(entry);
  }

  /** The walkers' route for the leader's last choice. A route is a list of island-local [x, z] points. */
  function plan(entry) {
    if (!entry.walkers) return;
    const [hx, hz] = xz(entry.homeCell);
    const out = entry.choice === "EXPAND" && entry.newCell != null ? xz(entry.newCell) : entry.choice === "SPLIT" && entry.childCell != null ? xz(entry.childCell) : null;
    if (out) {
      entry.route = [[hx + 0.4, hz + 0.3], out];
      entry.oneWay = entry.choice === "SPLIT";
    } else {
      const cells = (entry.cellList ?? []).slice(0, 6).map(xz);
      entry.route = cells.length > 1 ? [[hx, hz], ...cells.filter(([x, z]) => x !== hx || z !== hz)] : [[hx - 0.6, hz + 0.6], [hx + 0.9, hz + 0.9], [hx + 0.6, hz - 0.5], [hx - 0.5, hz - 0.4]];
      entry.oneWay = false;
    }
    const pts = entry.oneWay ? entry.route : [...entry.route, ...entry.route.slice(1, -1).reverse()];
    let len = 0;
    entry.legs = pts.map((p0, i) => {
      const p1 = pts[(i + 1) % pts.length];
      const d = Math.hypot(p1[0] - p0[0], p1[1] - p0[1]);
      const leg = { p0, p1, from: len, d };
      len += entry.oneWay && i === pts.length - 1 ? 0 : d;
      return leg;
    }).filter((l) => l.d > 0);
    entry.routeLen = Math.max(0.5, len);
  }

  /** Move the walkers along their route: 0.25 degrees a second, on the drawn ground, facing where they go. */
  function walk(entry, dt) {
    if (!entry.legs?.length) return;
    for (const w of entry.walkers) {
      w.t = (w.t + (dt * 0.25) / entry.routeLen) % 1;
      const at = w.t * entry.routeLen;
      const leg = entry.legs.find((l) => at >= l.from && at < l.from + l.d) ?? entry.legs[entry.legs.length - 1];
      const k = Math.min(1, Math.max(0, (at - leg.from) / leg.d));
      const x = leg.p0[0] + (leg.p1[0] - leg.p0[0]) * k + (w === entry.walkers[1] ? 0.07 : 0);
      const z = leg.p0[1] + (leg.p1[1] - leg.p0[1]) * k + (w === entry.walkers[2] ? 0.07 : 0);
      w.root.position.set(x, world.heightAt(x, z), z);
      w.root.rotation.y = Math.atan2(leg.p1[0] - leg.p0[0], leg.p1[1] - leg.p0[1]);
    }
  }

  function select(id) {
    const e = byId.get(id);
    if (!e) return;
    const at = e.center ? e.center.clone() : place(e.home.lat + 0.4, e.home.lon + 0.6);
    world.lookAt(at, 4.5);
    onSelect?.(id);
  }

  let order = [], turn = 0, lastTurn = 0;
  function update(data) {
    const { state, leaders } = data;
    for (const p of state.peoples) {
      let e = byId.get(p.id);
      const alive = p.status === "alive";
      if (!e && alive) {
        const home = cellLatLon(p.home);
        e = { id: p.id, home, mixers: [], cells: "" };
        e.beacon = beacon(colourOf(p.id));
        e.beacon.position.copy(place(home.lat, home.lon));
        group.add(e.beacon);
        const { el, bubble } = plate(p, leaders[p.id]);
        e.el = el;
        e.bubble = bubble;
        e.plate = new CSS2DObject(el);
        e.plate.position.copy(place(home.lat, home.lon)).add(new THREE.Vector3(0, 1.4, 0));
        group.add(e.plate);
        byId.set(p.id, e);
        e.homeCell = p.home;
        e.pending = { p, home }; // the camp is built when the camera first comes near
      }
      if (!e) continue;
      const key = p.cells.join(",");
      if (alive && key !== e.cells) {
        if (e.land) { group.remove(e.land); e.land.geometry.dispose(); }
        e.land = territoryMesh(p.cells, colourOf(p.id));
        group.add(e.land);
        e.cells = key;
      }
      for (const o of [e.beacon, e.plate, e.land, e.figures]) if (o) o.visible = alive && (o !== e.figures || o.visible);
      const l = leaders[p.id];
      e.el.querySelector("b").textContent = l?.name ?? "a new people";
      e.el.querySelector("span").textContent = label(p, leaders);
      const idx = Number.parseFloat(p.index);
      const i = e.el.querySelector("i");
      // 100 = where every people began; the plate says how far they have come.
      const pct = idx - 100;
      i.textContent = `${idx.toFixed(1)} · ${pct >= 0 ? "▲" : "▼"} ${Math.abs(pct).toFixed(pct > -10 && pct < 10 ? 1 : 0)}% since the start`;
      i.className = idx >= 100 ? "up" : "down";
      const said = l?.said?.at(-1);
      e.line = said && !said.fallback ? said.line : "";
      e.choice = said?.choice ?? "HOLD";
      e.cellList = p.cells;
      const ev = (state.events ?? []).filter((x) => x.people === p.id);
      e.newCell = ev.find((x) => x.kind === "expanded")?.cell ?? null;
      e.childCell = ev.find((x) => x.kind === "split")?.cell ?? null;
      plan(e);
      e.bubble.textContent = e.line;
      e.bubble.className = `gl-bubble ${e.choice.toLowerCase()}`;
    }
    order = [...byId.values()].filter((e) => e.line);
  }

  const clock = new THREE.Clock();
  const tmp = new THREE.Vector3();
  world.onFrame((t) => {
    const dt = clock.getDelta();
    const far = controls.distance > 40;
    document.getElementById("plates").classList.toggle("far", far);
    for (const e of byId.values()) {
      const near = camera.position.distanceTo(e.beacon.getWorldPosition(tmp));
      if (e.pending && near < 40) {
        const { p, home } = e.pending;
        e.pending = null;
        addCamp(e, p, home).catch((err) => console.error("camp", err));
      }
      if (e.figures?.visible) {
        for (const m of e.mixers) m.update(dt);
        walk(e, dt);
        for (const h of e.hunters ?? []) {
          // A wide loop out into the land and back round, at a run.
          h.a = (h.a + dt * 0.05) % 1;
          const ang = h.a * Math.PI * 2;
          const x = e.center.x + Math.cos(ang) * 2.3 * e.spread, z = e.center.z + Math.sin(ang) * 1.6 * e.spread;
          h.root.position.set(x, world.heightAt(x, z), z);
          h.root.rotation.y = Math.atan2(-Math.sin(ang) * 2.3, Math.cos(ang) * 1.6);
        }
      }
      if (e.figures) e.figures.visible = e.plate.visible && near < 30;
      // The beacon guides from afar; close in it fades so the people can be seen.
      e.beacon.children[0].material.uniforms && (e.beacon.children[0].material.uniforms.uFade.value = THREE.MathUtils.smoothstep(near, 4, 14));
    }
    const fade = THREE.MathUtils.clamp((controls.distance - 3) / 9, 0.28, 1);
    for (const m of Object.values(TREE)) { m.opacity = fade; m.depthWrite = fade > 0.95; }
    // Plates: the nearer one wins where two overlap on screen; the ones behind fade back.
    const cw = innerWidth, ch = innerHeight, shown = [];
    const list = [...byId.values()].filter((e) => e.plate.visible).map((e) => {
      const at = e.plate.getWorldPosition(new THREE.Vector3());
      const v = at.clone().project(camera);
      return { e, x: ((v.x + 1) / 2) * cw, y: ((1 - v.y) / 2) * ch, d: camera.position.distanceTo(at), w: e.el.offsetWidth || 160, h: e.el.offsetHeight || 44 };
    }).sort((a, b) => a.d - b.d);
    for (const q of list) {
      const hidden = shown.some((s) => Math.abs(s.x - q.x) < (s.w + q.w) / 2 - 4 && Math.abs(s.y - q.y) < (s.h + q.h) / 2 - 2);
      if (!hidden) shown.push(q);
      q.e.el.style.opacity = hidden ? "0.1" : "1";
      q.e.el.style.pointerEvents = hidden ? "none" : "auto";
      q.e.hiddenPlate = hidden;
    }
    // Far out: one bubble at a time, taking turns every 5 seconds; close in: every bubble in view.
    if (t - lastTurn > 5) { turn++; lastTurn = t; }
    const speakers = order.filter((e) => !e.hiddenPlate);
    for (const e of order) e.bubble.hidden = true;
    speakers.forEach((e, k) => { e.bubble.hidden = far ? k !== turn % Math.max(1, speakers.length) : !e.line; });
  });

  return { update, select, byId };
}

// Renders the gear models (STL files from engine-check's banner_meshes) as one scene, for the
// README banner. Loaded by tools/make_banner.py into a page that sets window.LAYOUT.
import * as THREE from 'three';
import { STLLoader } from 'three/addons/loaders/STLLoader.js';
import { mergeVertices, toCreasedNormals } from 'three/addons/utils/BufferGeometryUtils.js';

const { width, height, items, camera: cam, materials } = window.LAYOUT;
const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
renderer.setPixelRatio(window.devicePixelRatio);
renderer.setSize(width, height);
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.05;
document.body.appendChild(renderer.domElement);

const scene = new THREE.Scene();
// The models are Z-up, as SolidCraft draws them.
const world = new THREE.Group();
world.rotation.x = -Math.PI / 2;
scene.add(world);

const kinds = Object.fromEntries(Object.entries(materials).map(([k, m]) => [k, new THREE.MeshStandardMaterial(m)]));
const edges = new THREE.LineBasicMaterial({ color: window.LAYOUT.edge, transparent: true, opacity: 0.55 });
const loader = new STLLoader();

async function part(file, material) {
  const raw = loader.parse(await (await fetch(file)).arrayBuffer());
  const g = toCreasedNormals(mergeVertices(raw, 1e-4), Math.PI / 7);
  const mesh = new THREE.Mesh(g, kinds[material]);
  mesh.castShadow = mesh.receiveShadow = true;
  mesh.add(new THREE.LineSegments(new THREE.EdgesGeometry(raw, 35), edges));
  return mesh;
}

for (const item of items) {
  const group = new THREE.Group();
  for (const [file, material, place] of item.parts) {
    const m = await part(file, material);
    if (place) {
      m.rotation.set(...(place.rotate || [0, 0, 0]).map((d) => (d * Math.PI) / 180));
      m.position.set(...(place.at || [0, 0, 0]));
    }
    group.add(m);
  }
  // Place: rotate (degrees, XYZ about the model's own origin), then move.
  const r = item.rotate || [0, 0, 0];
  group.rotation.set(...r.map((d) => (d * Math.PI) / 180));
  group.position.set(...(item.at || [0, 0, 0]));
  const holder = new THREE.Group();
  holder.add(group);
  holder.rotation.z = ((item.spin || 0) * Math.PI) / 180;
  holder.position.set(...(item.place || [0, 0, 0]));
  world.add(holder);
}

const ground = new THREE.Mesh(new THREE.PlaneGeometry(4000, 4000), new THREE.ShadowMaterial({ opacity: window.LAYOUT.shadow }));
ground.receiveShadow = true;
ground.position.z = -0.01;
world.add(ground);

scene.add(new THREE.HemisphereLight(0xffffff, 0x8a8f99, 1.6));
const sun = new THREE.DirectionalLight(0xffffff, 2.6);
sun.position.set(-260, 520, 300);
sun.castShadow = true;
sun.shadow.mapSize.set(4096, 4096);
sun.shadow.radius = 6;
sun.shadow.bias = -0.0004;
Object.assign(sun.shadow.camera, { left: -500, right: 500, top: 500, bottom: -500, near: 1, far: 2000 });
scene.add(sun);
const fill = new THREE.DirectionalLight(0xdfe8ff, 0.8);
fill.position.set(300, 200, -200);
scene.add(fill);

const s = cam.size;
// The canvas spans the banner, but the view is centred on its right-hand `focus` pixels.
const focus = cam.focus || width;
const camera = new THREE.OrthographicCamera((-s * (2 * width - focus)) / height, (s * focus) / height, s, -s, 1, 5000);
camera.position.set(...cam.from);
camera.lookAt(...cam.at);
camera.updateProjectionMatrix();
renderer.render(scene, camera);
window.DONE = true;

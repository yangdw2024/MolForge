import type { BinaryMoleculeData } from "../types/studio";

/**
 * Generate a self-contained, zero-external-link interactive 3D HTML viewer
 * for sharing molecular structures with reviewers and collaborators.
 *
 * Security invariants (WaveCraft Playbook §3.2.7):
 *  - ZERO http(s):// external URLs (all JS/CSS inlined)
 *  - Strict CSP: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'
 *  - All user/molecule strings inserted solely via DOM `textContent` (no innerHTML XSS)
 */
export function buildOffline3DHtml(data: BinaryMoleculeData, title = "Molecule"): string {
  const atoms: Array<[number, number, number, number, number, string]> = [];
  for (let i = 0; i < data.numAtoms; i++) {
    const r = Math.round(data.atomRgba[i * 4]);
    const g = Math.round(data.atomRgba[i * 4 + 1]);
    const b = Math.round(data.atomRgba[i * 4 + 2]);
    const hex = `#${r.toString(16).padStart(2, "0")}${g.toString(16).padStart(2, "0")}${b.toString(16).padStart(2, "0")}`;
    atoms.push([
      Number(data.coords[i * 3].toFixed(4)),
      Number(data.coords[i * 3 + 1].toFixed(4)),
      Number(data.coords[i * 3 + 2].toFixed(4)),
      Number(data.vdwRadii[i].toFixed(3)),
      data.atomicNumbers[i],
      hex,
    ]);
  }
  const bonds: Array<[number, number]> = [];
  for (let b = 0; b < data.numBonds; b++) {
    bonds.push([data.bondPairs[b * 2], data.bondPairs[b * 2 + 1]]);
  }

  // Safely escape JSON for inline <script> (prevent </script> breakout)
  const payloadJson = JSON.stringify({
    title,
    numAtoms: data.numAtoms,
    numBonds: data.numBonds,
    center: [
      Number(data.center[0].toFixed(4)),
      Number(data.center[1].toFixed(4)),
      Number(data.center[2].toFixed(4)),
    ],
    radius: Number(Math.max(2, data.boundingRadius).toFixed(4)),
    atoms,
    bonds,
  }).replace(/</g, "\\u003c");

  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'" />
<title>MolForge 3D Viewer</title>
<style>
  html,body{margin:0;height:100%;overflow:hidden;font-family:Arial,sans-serif;background:#0f172a;color:#f1f5f9}
  body.light{background:#f8fafc;color:#0f172a}
  #hud{position:fixed;top:12px;left:12px;right:12px;display:flex;justify-content:space-between;align-items:center;pointer-events:none;gap:8px;flex-wrap:wrap}
  .pill{pointer-events:auto;background:rgba(15,23,42,.82);border:1px solid rgba(148,163,184,.28);border-radius:10px;padding:6px 10px;font-size:12px;display:flex;gap:8px;align-items:center}
  body.light .pill{background:rgba(255,255,255,.92);border-color:rgba(15,23,42,.15)}
  button{background:transparent;color:inherit;border:1px solid rgba(148,163,184,.35);border-radius:6px;padding:3px 8px;font-size:11px;cursor:pointer}
  button.active{background:#0d9488;color:#fff;border-color:#0d9488}
  canvas{display:block;width:100%;height:100%;cursor:grab}
  canvas:active{cursor:grabbing}
</style>
</head>
<body>
<canvas id="c"></canvas>
<div id="hud">
  <div class="pill"><strong id="ttl"></strong><span id="meta"></span></div>
  <div class="pill">
    <button data-mode="ball_stick" class="active">Ball &amp; Stick</button>
    <button data-mode="cpk">CPK</button>
    <button data-mode="licorice">Licorice</button>
    <button id="bgBtn">Light BG</button>
    <button id="rstBtn">Reset</button>
  </div>
</div>
<script id="mol-data" type="application/json">${payloadJson}</script>
<script>
(function(){
  var data = JSON.parse(document.getElementById('mol-data').textContent || '{}');
  document.getElementById('ttl').textContent = String(data.title || 'Molecule');
  document.getElementById('meta').textContent = data.numAtoms + ' atoms · ' + data.numBonds + ' bonds · Drag orbit / Wheel zoom';
  var canvas = document.getElementById('c');
  var ctx = canvas.getContext('2d');
  var mode = 'ball_stick', light = false, yaw = -0.6, pitch = 0.25, zoom = 1.0;
  var dragging = false, lx = 0, ly = 0;

  function resize(){
    var dpr = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.max(1, Math.floor(window.innerWidth * dpr));
    canvas.height = Math.max(1, Math.floor(window.innerHeight * dpr));
    draw();
  }
  function rot(x,y,z){
    var cy=Math.cos(yaw), sy=Math.sin(yaw), cp=Math.cos(pitch), sp=Math.sin(pitch);
    var x1 = x*cy + z*sy, z1 = -x*sy + z*cy;
    var y2 = y*cp - z1*sp, z2 = y*sp + z1*cp;
    return [x1, y2, z2];
  }
  function draw(){
    var w=canvas.width, h=canvas.height, cx=data.center[0], cy=data.center[1], cz=data.center[2];
    ctx.fillStyle = light ? '#f8fafc' : '#0f172a';
    ctx.fillRect(0,0,w,h);
    var scale = (Math.min(w,h) * 0.36 / Math.max(1, data.radius)) * zoom;
    var dist = data.radius * 3.8;
    var proj = new Array(data.atoms.length);
    for (var i=0;i<data.atoms.length;i++){
      var a=data.atoms[i], r=rot(a[0]-cx,a[1]-cy,a[2]-cz);
      var k = dist / Math.max(0.5, dist - r[2]);
      proj[i] = { x: w/2 + r[0]*scale*k, y: h/2 - r[1]*scale*k, z: r[2], k: k, rad: a[3], znum: a[4], col: a[5] };
    }
    if (mode !== 'cpk' && data.bonds.length <= 12000){
      ctx.lineWidth = Math.max(1, (mode === 'licorice' ? 0.16 : 0.085) * scale * 1.4);
      ctx.lineCap = 'round';
      ctx.strokeStyle = light ? 'rgba(51,65,85,0.85)' : 'rgba(203,213,225,0.78)';
      ctx.beginPath();
      for (var b=0;b<data.bonds.length;b++){
        var p=proj[data.bonds[b][0]], q=proj[data.bonds[b][1]];
        if (!p || !q) continue;
        ctx.moveTo(p.x,p.y); ctx.lineTo(q.x,q.y);
      }
      ctx.stroke();
    }
    var order = proj.map(function(_,i){return i;}).sort(function(a,b){return proj[a].z-proj[b].z;});
    for (var idx=0;idx<order.length;idx++){
      var p=proj[order[idx]];
      var rr = mode==='cpk' ? p.rad : mode==='licorice' ? 0.16 : p.rad * 0.28;
      var px = Math.max(1.5, rr * scale * p.k);
      ctx.fillStyle = p.col;
      ctx.beginPath(); ctx.arc(p.x, p.y, px, 0, Math.PI*2); ctx.fill();
      ctx.strokeStyle = light ? 'rgba(15,23,42,0.22)' : 'rgba(255,255,255,0.22)';
      ctx.lineWidth = 0.8; ctx.stroke();
    }
  }
  canvas.addEventListener('mousedown', function(e){dragging=true;lx=e.clientX;ly=e.clientY;});
  window.addEventListener('mouseup', function(){dragging=false;});
  window.addEventListener('mousemove', function(e){if(!dragging)return;yaw+=(e.clientX-lx)*0.008;pitch=Math.max(-1.45,Math.min(1.45,pitch+(e.clientY-ly)*0.008));lx=e.clientX;ly=e.clientY;draw();});
  canvas.addEventListener('wheel', function(e){e.preventDefault();zoom=Math.max(0.25,Math.min(8,zoom*(e.deltaY>0?0.9:1.11)));draw();},{passive:false});
  document.querySelectorAll('button[data-mode]').forEach(function(btn){
    btn.addEventListener('click', function(){
      mode = btn.getAttribute('data-mode');
      document.querySelectorAll('button[data-mode]').forEach(function(b){b.classList.toggle('active', b===btn);});
      draw();
    });
  });
  document.getElementById('bgBtn').addEventListener('click', function(e){
    light = !light;
    document.body.classList.toggle('light', light);
    e.target.textContent = light ? 'Dark BG' : 'Light BG';
    draw();
  });
  document.getElementById('rstBtn').addEventListener('click', function(){yaw=-0.6;pitch=0.25;zoom=1.0;draw();});
  window.addEventListener('resize', resize);
  resize();
})();
</script>
</body>
</html>`;
}

export function downloadOffline3DHtml(data: BinaryMoleculeData, title = "Molecule"): void {
  const html = buildOffline3DHtml(data, title);
  const blob = new Blob([html], { type: "text/html;charset=utf-8" });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  const slug = title.replace(/[^a-zA-Z0-9_-]+/g, "_").slice(0, 48) || "molecule";
  a.download = `${slug}_3d_offline.html`;
  a.click();
  URL.revokeObjectURL(a.href);
}

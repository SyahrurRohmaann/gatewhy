import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 23000, pending = new Map();
function send(o){ p.stdin.write(JSON.stringify(o)+'\n'); }
function request(method, params){ const id = ++idSeq; return new Promise((res,rej)=>{ pending.set(id,{res,rej}); send({jsonrpc:'2.0',id,method,params}); }); }
p.stderr.on('data', ()=>{});
p.stdout.on('data', d => {
  buf += d.toString();
  let i;
  while ((i = buf.indexOf('\n')) >= 0) {
    const line = buf.slice(0,i); buf = buf.slice(i+1);
    if (!line.trim()) continue;
    let j; try { j = JSON.parse(line); } catch { continue; }
    if (j.id && pending.has(j.id)) { const {res,rej} = pending.get(j.id); pending.delete(j.id); j.error ? rej(new Error(JSON.stringify(j.error))) : res(j.result); }
  }
});
const sleep = ms => new Promise(r => setTimeout(r, ms));
function textOf(result){
  if (!result) return '';
  if (Array.isArray(result.content)) return result.content.map(c => c.text || '').join('\n');
  return JSON.stringify(result);
}
async function run(command, params={}){
  const r = await request('tools/call', { name:'run_command', arguments:{ command, params } });
  return textOf(r);
}
async function tool(name, args){
  const r = await request('tools/call', { name, arguments: args });
  return textOf(r);
}
const FRAME_ID = 21474836488;
const PAGE2_ID = 21474836481;
const FONT = 'IBM Plex Mono';
const VOID = '#000000', LUMIN = '#FFFFFF';
const INK_DIM = '#B8B8B8', INK_FAINT = '#8C8C8C';
const HAIR = '#E6E6E6', HAIR_DIM = '#737373', HAIR_FAINT = '#2E2E2E';

const newIds = [];
function parseId(txt){
  try { const j = JSON.parse(txt); return j.id || (j.ids && j.ids[0]) || null; } catch { return null; }
}
async function createText(chars, x, y, o = {}){
  const params = { characters: chars, x, y, props: { fontFamily: FONT, fontSize: o.size || 12, fill: o.fill || LUMIN,
    ...(o.weight ? { fontWeight: o.weight } : {}), ...(o.ls ? { letterSpacing: o.ls } : {}),
    ...(o.w ? { width: o.w, textAutoResize: 'height' } : {}) } };
  if (o.w) params.width = o.w;
  const res = await run('text.create', params);
  const id = parseId(res);
  if (id) newIds.push(id); else console.log('TEXT FAIL', chars.slice(0,30), res.slice(0,160));
  return id;
}
async function createRect(x, y, w, h, o = {}){
  const props = { fill: o.fill || VOID, cornerRadius: 0 };
  if (o.stroke) { props.stroke = o.stroke; props.strokeWeight = o.strokeWeight || 1; }
  const res = await run('node.create', { type: 'rectangle', x, y, width: w, height: h, props });
  const id = parseId(res);
  if (id) newIds.push(id); else console.log('RECT FAIL', res.slice(0,160));
  return id;
}
async function nodeField(id, field){
  try { const j = JSON.parse(await tool('get_node', { id, depth: 0 })); return j[field]; } catch { return null; }
}
async function moveTo(id, x, y){
  return run('transform.moveTo', { ids: [id], x, y });
}
async function rightAlign(id, rightEdge){
  const w = await nodeField(id, 'width');
  const y = await nodeField(id, 'y');
  if (w != null && y != null) return moveTo(id, Math.round(rightEdge - w), y);
  return 'SKIP';
}

(async () => {
  await request('initialize', { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'gatewhy-agent', version: '0.1' } });
  send({ jsonrpc: '2.0', method: 'notifications/initialized' });
  await run('collab.join', { link: 'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(4000);
  console.log('SELECT PAGE2:', (await run('page.select', { id: PAGE2_ID })).slice(0, 120));

  // 0) extend frame height + move footer texts down
  console.log('FRAME HEIGHT SET:', (await run('node.set', { ids: [FRAME_ID], height: 1424 })).slice(0, 150), '-> h=', await nodeField(FRAME_ID, 'height'));
  console.log('FOOTER L MOVE:', (await moveTo(21474836544, 48, 1370)).slice(0, 100));
  console.log('FOOTER R MOVE:', (await moveTo(21474836545, 1180, 1370)).slice(0, 100));
  await createRect(48, 1352, 1344, 1, { fill: HAIR }); // footer rule
  await sleep(300);

  // 1) LOG panel: x48..848, y832..1032
  await createRect(48, 832, 800, 200, { stroke: HAIR });
  await createText('LOG KEJADIAN', 62, 846, { size: 11, ls: '24%', fill: INK_DIM });
  const logRight = await createText('TERAKHIR', 760, 846, { size: 11, ls: '24%', fill: INK_DIM });
  await createRect(48, 872, 800, 1, { fill: HAIR_FAINT });
  const loglines = [
    ['09:41:07', '429', 'backup-eu masuk cooldown 60 dtk (naik tangga) — request dialihkan ke dahl-primary'],
    ['09:38:52', '401', 'legacy-key retire 30 mnt, error asli diteruskan ke klien'],
    ['09:31:10', 'RELOAD', 'config.toml valid: pool dibangun ulang, state cooldown direset'],
    ['09:12:44', 'PROBE', 'dahl-primary kembali aktif setelah jendela cooldown lewat'],
  ];
  let ly = 888;
  for (let i = 0; i < loglines.length; i++) {
    const [time, tag, text] = loglines[i];
    await createText(time, 62, ly, { size: 12, fill: INK_FAINT });
    await createText(tag, 140, ly, { size: 12, weight: 600 });
    await createText(text, 196, ly, { size: 12, w: 632 });
    if (i < 3) await createRect(62, ly + 24, 772, 1, { fill: HAIR_FAINT });
    ly += 34;
  }
  if (logRight) console.log('LOG CAP RIGHT:', (await rightAlign(logRight, 834)).slice(0, 100));
  await sleep(300);

  // 2) MODEL panel: x872..1392, y832..1072
  await createRect(872, 832, 520, 240, { stroke: HAIR });
  await createText('MODEL & ALIAS', 886, 846, { size: 11, ls: '24%', fill: INK_DIM });
  const modelRight = await createText('REQ 24 JAM', 1286, 846, { size: 11, ls: '24%', fill: INK_DIM });
  await createRect(872, 872, 520, 1, { fill: HAIR_FAINT });
  const modelRows = [
    ['DeepSeek-Uncen', 'deepseek-ai/DeepSeek-V4-Flash-0731', 'INJEKSI', '6.204'],
    ['GLM-Uncen', 'zai-org/GLM-5.3-Flash', 'INJEKSI', '3.917'],
    ['MiniMax-M2.7', 'MiniMaxAI/MiniMax-M2.7', 'INJEKSI', '2.359'],
    ['GLM.5.3-Flash', 'zai-org/GLM-5.3-Flash', '—', '1.102'],
  ];
  let my = 888;
  for (let i = 0; i < modelRows.length; i++) {
    const [name, up, tag, cnt] = modelRows[i];
    await createText(name, 886, my, { size: 13, weight: 600 });
    await createText(up, 886, my + 18, { size: 11, fill: INK_FAINT, w: 300 });
    if (tag === 'INJEKSI') {
      await createRect(1200, my + 1, 66, 20, { stroke: HAIR_DIM });
      await createText('INJEKSI', 1208, my + 4, { size: 11, ls: '18%' });
    } else {
      await createText('—', 1216, my, { size: 12, fill: INK_FAINT });
    }
    const cid = await createText(cnt, 1339, my, { size: 13, weight: 600 });
    if (cid) await rightAlign(cid, 1378);
    if (i < 3) await createRect(886, my + 38, 492, 1, { fill: HAIR_FAINT });
    my += 46;
  }
  if (modelRight) console.log('MODEL CAP RIGHT:', (await rightAlign(modelRight, 1378)).slice(0, 100));
  await sleep(300);

  // 3) GATEWAY panel: x872..1392, y1088..1316
  await createRect(872, 1088, 520, 228, { stroke: HAIR });
  await createText('GATEWAY', 886, 1102, { size: 11, ls: '24%', fill: INK_DIM });
  const gwRight = await createText('CONFIG.TOML', 1276, 1102, { size: 11, ls: '24%', fill: INK_DIM });
  await createRect(872, 1128, 520, 1, { fill: HAIR_FAINT });
  const kv = [
    ['Versi', '0.1.0'],
    ['Batas body', '16 MiB'],
    ['Timeout', '15 dtk sambung · 180 dtk total'],
    ['Retry', 'maks. 3 attempt'],
    ['Hot reload', 'aktif · notify'],
  ];
  let ky = 1144;
  for (const [k, v] of kv) {
    await createText(k, 886, ky, { size: 12, ls: '14%', fill: INK_DIM });
    const vid = await createText(v, 1100, ky, { size: 12, weight: 600 });
    if (vid) await rightAlign(vid, 1378);
    ky += 26;
  }
  await createText('Kontrol tulis (tambah/hapus key) menunggu Admin API, roadmap tahap 4. Halaman ini membaca, bukan mengarang.', 886, 1280, { size: 11, fill: INK_FAINT, w: 492 });
  if (gwRight) console.log('GW CAP RIGHT:', (await rightAlign(gwRight, 1378)).slice(0, 100));
  await sleep(500);

  // 4) reparent all new layers into frame (top)
  console.log('NEW LAYERS:', newIds.length);
  console.log('REPARENT:', (await run('node.reparent', { ids: newIds, parent: FRAME_ID })).slice(0, 200));
  await sleep(800);

  // 5) verify + export
  const frameTxt = await tool('get_node', { id: FRAME_ID, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL', frameTxt.slice(0, 200)); }
  const OUT = 'D:\\Project Web\\gatewhy\\tools\\figcraft\\gatewhy-frame4.png';
  console.log('EXPORT:', (await run('file.export', { ids: [FRAME_ID], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG4_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG4_MISSING', e.message); }
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { p.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { p.kill(); } catch {} process.exit(2); }, 300000);

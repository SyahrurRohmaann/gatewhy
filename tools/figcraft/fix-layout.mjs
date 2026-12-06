import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 19000, pending = new Map();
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
// Field vectors + onset + captions (current ids from inspect)
const BARS = 38654705685, SINE = 38654705686, ONSET_SQ = 38654705687, ONSET_BG = 38654705688, ONSET_TX = 38654705689, CAP_BAR = 38654705690, CAP_SINE = 38654705691;
// Row columns: alias label/upstream ids per row
const ALIAS_COL = [
  { label: 21474836500, model: 21474836501 },
  { label: 21474836513, model: 21474836514 },
  { label: 21474836527, model: 21474836528 },
  { label: 21474836539, model: 21474836540 },
];
// Buttons
const BTN = [
  { frame: 21474836502, text: 21474836503 },
  { frame: 21474836515, text: 21474836516 },
  { frame: 21474836529, text: 21474836530 },
  { frame: 21474836541, text: 21474836542 },
];
(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(4000);
  console.log('SELECT PAGE2:', (await run('page.select', { id: PAGE2_ID })).slice(0,120));

  // Diagnose current fills of retire button frame + text, and fonts of a few texts
  for (const id of [BTN[2].frame, BTN[2].text, 38654705685, 38654705679]) {
    console.log('NODE', id, ':', (await tool('get_node', { id, depth:0 })).slice(0,700));
  }

  // 1) Field vectors: move up so they sit inside panel (panel plot area y188..384)
  // bars: y 243.4 -> 196 (height 180 -> bottom 376, inside). sine: y 260.9 -> 213 (bottom 393? no: 213+180=393 > 384) -> use 196 too for sine baseline alignment? Sine points were built for its own box; keep relative: move both by same delta -47.4: bars 196, sine 213.5 bottom 393.5 still 9.5 over. Move by -57: bars 186.4 (top crosses rule at 188 by 1.6, fine visually bars start below rule mostly), sine 203.9 bottom 383.9 inside.
  console.log('MOVE BARS:', (await run('transform.moveTo', { ids:[BARS], x:696, y:190 })).slice(0,200));
  console.log('MOVE SINE:', (await run('transform.moveTo', { ids:[SINE], x:696, y:208 })).slice(0,200));
  await sleep(400);
  // Onset square+label: keep aligned with bars top area; square at (1120,252) relative to bars box (696,243) -> rel (424, 9). New bars y=190 -> square y=199. But that puts marker near top of bars where tallest bars are; in HTML marker sits at onset column around mid-height. Keep square at y=252 page (absolute), it's fine where it is; bars now extend higher so square will sit ON bars. Make square white fill so it reads on bars.
  console.log('ONSET SQ FILL:', (await run('node.set', { ids:[ONSET_SQ], fill:'#FFFFFF' })).slice(0,200));
  await sleep(300);

  // 2) Alias column: move label+model left to x=1000 (button starts 1232; model longest 221px -> ends 1221)
  for (const c of ALIAS_COL) {
    const lx = await tool('get_node', { id:c.label, depth:0 });
    const mx = await tool('get_node', { id:c.model, depth:0 });
    let ly, my, mh;
    try { const j = JSON.parse(lx); ly = j.y; } catch {}
    try { const j = JSON.parse(mx); my = j.y; mh = j.height; } catch {}
    console.log('ALIAS MOVE label', c.label, (await run('transform.moveTo', { ids:[c.label], x:1000, y:ly })).slice(0,120));
    console.log('ALIAS MOVE model', c.model, (await run('transform.moveTo', { ids:[c.model], x:1000, y:my })).slice(0,120));
    await sleep(200);
  }

  // 3) Retire button: inspect first (printed above); force frame white fill + black text via node.set on frame fill white, text fill black; and row1/2/4 buttons keep dark style but ensure text fits: shrink DAFTARKAN text font to 11.
  console.log('BTN3 FRAME SET:', (await run('node.set', { ids:[BTN[2].frame], fill:'#FFFFFF' })).slice(0,200));
  console.log('BTN3 TEXT SET:', (await run('node.set', { ids:[BTN[2].text], fill:'#000000' })).slice(0,200));
  console.log('BTN4 TEXT FONT:', (await run('node.set', { ids:[BTN[3].text], fontSize:11 })).slice(0,200));
  await sleep(400);

  // 4) Re-export frame PNG
  const OUT = 'D:\\Project Web\\gatewhy\\tools\\figcraft\\gatewhy-frame2.png';
  console.log('EXPORT:', (await run('file.export', { ids:[FRAME_ID], format:'png', scale:1, path:OUT })).slice(0,300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG2_BYTES:', fs.statSync(OUT).size); } catch(e){ console.log('PNG2_MISSING', e.message); }
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 240000);

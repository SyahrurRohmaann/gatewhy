import { spawn } from 'child_process';
const CLI = 'C:\\Program Files\\ArtCraft\\FigCraft\\figcraft-cli.exe';
const p = spawn(CLI, ['mcp','--headless','--automation-allow-server','ws://192.168.1.7:47900','--automation-read-root','D:\\Project Web\\gatewhy','--automation-write-root','D:\\Project Web\\gatewhy'], { stdio: ['pipe','pipe','pipe'] });
let buf = '', idSeq = 15000, pending = new Map();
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
const FRAME_ID = 21474836488;
const PAGE2_ID = 21474836481;
const TEST_VECTORS = [25769803777, 25769803778, 25769803779, 34359738369];
const SHELL_IDS = [
  38654705665,38654705666,38654705667,38654705668,38654705669,38654705670,38654705671,38654705672,38654705673,
  38654705674,38654705675,38654705676,38654705677,38654705678,38654705679,38654705680,
  38654705681,38654705682,38654705683,38654705684,38654705685,38654705686,38654705687,38654705688,38654705689,
  38654705690,38654705691
];
const ROW_IDS = [];
for (let i = 21474836489; i <= 21474836545; i++) ROW_IDS.push(i);

function summarize(txt){
  try {
    const j = JSON.parse(txt);
    return { id: j.id, type: j.type, name: j.name, children: (j.children||[]).length,
      x: j.x, y: j.y, w: j.width, h: j.height,
      first: (j.children||[]).slice(0,3).map(c => c.id) };
  } catch { return txt.slice(0,500); }
}

(async () => {
  await request('initialize', { protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'gatewhy-agent',version:'0.1'} });
  send({ jsonrpc:'2.0', method:'notifications/initialized' });
  await run('collab.join', { link:'figcraft://join?host=192.168.1.7:47900&file=local&token=local-3d6e5950c85' });
  await sleep(4000);
  console.log('SELECT PAGE1:', (await run('page.select', { id:1 })).slice(0,120));

  console.log('--- STEP A: delete 4 test vectors on Page 1 ---');
  console.log((await run('edit.delete', { ids: TEST_VECTORS })).slice(0,300));
  await sleep(500);

  console.log('--- STEP B: move shell layers Page1 -> Page2 ---');
  console.log((await run('object.moveToPage', { ids: SHELL_IDS, page: PAGE2_ID })).slice(0,400));
  await sleep(800);

  console.log('--- STEP C1: reparent shell into frame (bottom) ---');
  console.log((await run('node.reparent', { ids: SHELL_IDS, parent: FRAME_ID, index: 0 })).slice(0,400));
  await sleep(800);

  console.log('--- STEP C2: reparent rows into frame (top) ---');
  console.log((await run('node.reparent', { ids: ROW_IDS, parent: FRAME_ID })).slice(0,400));
  await sleep(800);

  console.log('--- STEP D: opening page = Gatewhy ---');
  console.log((await run('page.setOpening', { id: PAGE2_ID })).slice(0,300));
  await sleep(500);

  console.log('--- STEP E: select Page2 and verify ---');
  console.log((await run('page.select', { id: PAGE2_ID })).slice(0,120));
  await sleep(1000);
  console.log('FRAME:', JSON.stringify(summarize(await run('inspect.document', { depth:0 }).catch(()=>''))));
  const frameNode = await request('tools/call', { name:'get_node', arguments:{ id: FRAME_ID, depth:1 } });
  console.log('FRAME_NODE:', JSON.stringify(summarize(textOf(frameNode))));
  console.log('PAGE_LIST:', (await run('page.list', {})).slice(0,600));
  console.log('PAGE1_NODE:', JSON.stringify(summarize(textOf(await request('tools/call', { name:'get_node', arguments:{ id:1, depth:1 } })))));
  p.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try{p.kill();}catch{} process.exit(1); });
setTimeout(()=>{ console.log('TIMEOUT'); try{p.kill();}catch{} process.exit(2); }, 240000);

import { makeClient, joinLive } from './build-lib.mjs';

const client = makeClient(34500);
const { run, sleep, tool, nodeField } = client;
const FRAME_ID = 107374182402;
const PAGE_ID = 107374182401;

async function findTextByChars(pageId, target) {
  const txt = await tool('get_node', { id: pageId, depth: 1 });
  try {
    const j = JSON.parse(txt);
    const frame = (j.children || []).find(c => c.id === FRAME_ID) || j;
    const kids = frame.children || [];
    const hits = kids.filter(k => (k.characters || '').startsWith(target));
    return hits;
  } catch { return []; }
}

(async () => {
  await joinLive(client);
  console.log('SELECT PAGE:', (await run('page.select', { id: PAGE_ID })).slice(0, 120));
  await sleep(600);

  const lede = (await findTextByChars(PAGE_ID, 'Kelola key upstream'))[0];
  const backend = (await findTextByChars(PAGE_ID, 'BACKEND: ADMIN API'))[0];
  const searchCap = (await findTextByChars(PAGE_ID, 'PENCARIAN LOKAL'))[0];
  console.log('FOUND lede=', lede && lede.id, 'backend=', backend && backend.id, 'searchCap=', searchCap && searchCap.id);

  if (backend) {
    console.log('BACKEND DEL:', (await run('edit.delete', { ids: [backend.id] })).slice(0, 200));
  }
  if (lede) {
    console.log('LEDE MOVE:', (await run('transform.moveTo', { ids: [lede.id], x: 48, y: 224 })).slice(0, 120));
  }
  if (searchCap) {
    console.log('SEARCHCAP WIDTH:', (await run('node.set', { ids: [searchCap.id], width: 480, textAutoResize: 'height' })).slice(0, 150),
      '-> w=', await nodeField(searchCap.id, 'width'), 'h=', await nodeField(searchCap.id, 'height'));
    await sleep(300);
  }
  await sleep(500);
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-pool.png';
  console.log('EXPORT:', (await run('file.export', { ids: [FRAME_ID], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 180000);

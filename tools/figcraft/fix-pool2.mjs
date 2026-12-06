import { makeClient, joinLive } from './build-lib.mjs';

const client = makeClient(36000);
const { run, sleep, tool, nodeField } = client;
const FRAME_ID = 107374182402;
const PAGE_ID = 107374182401;

(async () => {
  await joinLive(client);
  console.log('SELECT PAGE:', (await run('page.select', { id: PAGE_ID })).slice(0, 120));
  await sleep(800);

  const docTxt = await tool('inspect_document', { depth: 2 });
  let targets = {};
  try {
    const j = JSON.parse(docTxt);
    const pages = j.pages || [];
    for (const pg of pages) {
      const walk = (n) => {
        if (n.type === 'TEXT' && n.characters) {
          const c = n.characters;
          if (c.startsWith('Kelola key upstream')) targets.lede = n.id;
          if (c.startsWith('BACKEND: ADMIN API')) targets.backend = n.id;
          if (c.startsWith('PENCARIAN LOKAL')) targets.searchCap = n.id;
        }
        for (const ch of (n.children || [])) walk(ch);
      };
      walk(pg);
    }
  } catch (e) { console.log('PARSEFAIL', e.message, docTxt.slice(0, 200)); }
  console.log('TARGETS:', JSON.stringify(targets));

  if (targets.backend) console.log('BACKEND DEL:', (await run('edit.delete', { ids: [targets.backend] })).slice(0, 200));
  if (targets.lede) console.log('LEDE MOVE:', (await run('transform.moveTo', { ids: [targets.lede], x: 48, y: 224 })).slice(0, 120));
  if (targets.searchCap) {
    console.log('SEARCHCAP WIDTH:', (await run('node.set', { ids: [targets.searchCap], width: 480, textAutoResize: 'height' })).slice(0, 150),
      '-> w=', await nodeField(targets.searchCap, 'width'), 'h=', await nodeField(targets.searchCap, 'height'));
  }
  await sleep(600);
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-pool.png';
  console.log('EXPORT:', (await run('file.export', { ids: [FRAME_ID], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 180000);

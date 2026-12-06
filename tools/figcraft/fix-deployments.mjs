import { makeClient, joinLive } from './build-lib.mjs';

const client = makeClient(53000);
const { run, sleep, tool } = client;
const FRAME_ID = 158913789954;
const PAGE_ID = 158913789953;

(async () => {
  await joinLive(client);
  console.log('SELECT PAGE:', (await run('page.select', { id: PAGE_ID })).slice(0, 120));
  await sleep(800);
  const docTxt = await tool('inspect_document', { depth: 2 });
  let roleId = null, statusId = null;
  try {
    const j = JSON.parse(docTxt);
    const walk = (n) => {
      if (n.type === 'TEXT' && n.characters) {
        if (n.characters.startsWith('FALLBACK')) roleId = n.id;
        if (n.characters.startsWith('RETIRE (0/2 KEY)')) statusId = n.id;
      }
      for (const ch of (n.children || [])) walk(ch);
    };
    for (const pg of (j.pages || [])) walk(pg);
  } catch (e) { console.log('PARSEFAIL', e.message); }
  console.log('ROLE:', roleId, 'STATUS:', statusId);
  if (roleId) console.log('ROLE SET:', (await run('node.set', { ids: [roleId], characters: 'FALLBACK' })).slice(0, 200));
  if (statusId) console.log('STATUS MOVE:', (await run('transform.moveTo', { ids: [statusId], x: 880, y: 878 })).slice(0, 150));
  await sleep(600);
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-deployments.png';
  console.log('EXPORT:', (await run('file.export', { ids: [FRAME_ID], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 240000);

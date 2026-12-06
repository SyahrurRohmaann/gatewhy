import { makeClient, joinLive } from './build-lib.mjs';

const client = makeClient(45500);
const { run, sleep, tool, nodeField } = client;
const FRAME_ID = 137438953474;
const PAGE_ID = 137438953473;

async function findTexts(starts) {
  const docTxt = await tool('inspect_document', { depth: 2 });
  const out = {};
  try {
    const j = JSON.parse(docTxt);
    const walk = (n) => {
      if (n.type === 'TEXT' && n.characters) {
        for (const s of starts) if (n.characters.startsWith(s) && !out[s]) out[s] = n.id;
      }
      for (const ch of (n.children || [])) walk(ch);
    };
    for (const pg of (j.pages || [])) walk(pg);
  } catch (e) { console.log('PARSEFAIL', e.message); }
  return out;
}

(async () => {
  await joinLive(client);
  console.log('SELECT PAGE:', (await run('page.select', { id: PAGE_ID })).slice(0, 120));
  await sleep(800);
  const f = await findTexts(['PROVIDER BARU', 'baru terdeteksi', 'deployment lokal belum masuk pool']);
  console.log('FOUND:', JSON.stringify(f));

  if (f['PROVIDER BARU']) {
    const w = await nodeField(f['PROVIDER BARU'], 'width');
    const y = await nodeField(f['PROVIDER BARU'], 'y');
    console.log('PROVIDER BARU text w=', w, ' -> move left so right edge = 1392');
    console.log('MOVE:', (await run('transform.moveTo', { ids: [f['PROVIDER BARU']], x: Math.round(1378 - w), y })).slice(0, 120));
  }
  for (const key of ['baru terdeteksi', 'deployment lokal belum masuk pool']) {
    if (f[key]) {
      console.log('WHY', key, 'WIDTH:', (await run('node.set', { ids: [f[key]], width: 160, textAutoResize: 'height' })).slice(0, 150),
        '-> h=', await nodeField(f[key], 'height'));
      const y = await nodeField(f[key], 'y');
      console.log('WHY', key, 'MOVE UP 6:', (await run('transform.moveTo', { ids: [f[key]], x: 1035, y: y - 6 })).slice(0, 120));
    }
  }
  await sleep(600);
  const docTxt2 = await tool('inspect_document', { depth: 2 });
  const daftarIds = [];
  try {
    const j = JSON.parse(docTxt2);
    const walk = (n) => {
      if (n.type === 'TEXT' && n.characters && n.characters.startsWith('DAFTARKAN')) daftarIds.push({ id: n.id, y: n.y, x: n.x, w: n.width });
      for (const ch of (n.children || [])) walk(ch);
    };
    for (const pg of (j.pages || [])) walk(pg);
  } catch {}
  console.log('DAFTARKAN texts:', JSON.stringify(daftarIds));
  for (const d of daftarIds) {
    console.log('DAFTARKAN MOVE', d.id, (await run('transform.moveTo', { ids: [d.id], x: Math.round(1378 - d.w), y: d.y })).slice(0, 120));
  }
  await sleep(500);
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-providers.png';
  console.log('EXPORT:', (await run('file.export', { ids: [FRAME_ID], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 240000);

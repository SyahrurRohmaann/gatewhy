/* Gatewhy console — shared helpers (web-pages). Inlined per page
   instead: pages are served as standalone embedded files, so each
   page carries this exact block. Kept here as the single source
   for editors; runtime copies live inside each .html file. */
function gwEsc(s){ return String(s).replace(/[&<>"']/g,function(c){return {"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c];}); }
function gwFmt(n){ return Number(n||0).toLocaleString("id-ID"); }
function gwParseLabels(s){ var out={},m,re=/([a-zA-Z_][a-zA-Z0-9_]*)="((?:[^"\\]|\\.)*)"/g; while((m=re.exec(s))) out[m[1]]=m[2].replace(/\\(.)/g,"$1"); return out; }
async function gwMetrics(){
  var text = await (await fetch("/metrics",{cache:"no-store"})).text();
  var series = [];
  text.split("\n").forEach(function(line){
    if(!line||line[0]==="#") return;
    var sp=line.lastIndexOf(" "); if(sp<0) return;
    var head=line.slice(0,sp), val=parseFloat(line.slice(sp+1)); if(!isFinite(val)) return;
    var brace=head.indexOf("{"), name=brace<0?head:head.slice(0,brace);
    series.push({name:name, labels:brace<0?{}:gwParseLabels(head.slice(brace)), value:val});
  });
  return series;
}
async function gwStrip(){
  try{
    var h = await fetch("/healthz",{cache:"no-store"});
    var series = await gwMetrics();
    var healthy=0,total=0;
    series.forEach(function(s){ if(s.name==="gatewhy_pool_keys"){ total++; if(s.labels.state==="available") healthy++; }});
    document.getElementById("strip-status").innerHTML = h.ok
      ? '<span class="ok-dot" aria-hidden="true"></span><b>GATEWAY OK</b> · /healthz 200'
      : "<b>GATEWAY TAK TERJANGKAU</b> · "+h.status;
    var el=document.getElementById("strip-pool");
    if(el) el.innerHTML = "POOL UPSTREAM <b>"+healthy+"/"+total+" KEY SEHAT</b>";
  }catch(e){
    document.getElementById("strip-status").innerHTML="<b>GATEWAY TAK TERJANGKAU</b>";
  }
}
function gwClock(){
  var reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var clock = document.getElementById("clock");
  if(!clock) return;
  function tick(){ var d=new Date(); clock.textContent=[d.getUTCHours(),d.getUTCMinutes(),d.getUTCSeconds()].map(function(n){return String(n).padStart(2,"0")}).join(":"); }
  tick(); if(!reduced) setInterval(tick,1000);
}
function gwBoot(){ gwClock(); gwStrip(); setInterval(gwStrip,5000); }

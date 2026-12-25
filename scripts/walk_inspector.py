"""A random walk through the Inspector and the Edits panel, in headless Firefox:
  uv run --no-project --with playwright python scripts/walk_inspector.py <pack> [seed] [seconds] [web]
Random cell edits, undo, redo, loop moves, layers and tracks added, removed and moved, searches and
other takes. After each step every shown cell must equal the engine's take and the list its log; at
the end the saved log must replay on a fresh page to the same take. Prints the seed. Exits 1 on a
fault. Not in check.sh: run it after a change to either."""
import functools,http.server,sys,threading,time
from playwright.sync_api import sync_playwright
class Q(http.server.SimpleHTTPRequestHandler):
    def log_message(self,*a): pass
A=sys.argv[1:]+["","","",""]; pack,seed,secs,web=A[0] or "granby",int(A[1] or 1),float(A[2] or 30),A[3] or "web"
srv=http.server.ThreadingHTTPServer(("127.0.0.1",0),functools.partial(Q,directory=web)); threading.Thread(target=srv.serve_forever,daemon=True).start()
JS=r"""async ([seed,ms])=>{
const G=window.__studio,$=(i)=>document.getElementById(i),sl=(t)=>new Promise(r=>setTimeout(r,t));
const {S,cmd}=await import('./studio_state.js');
let a=seed>>>0;const R=()=>{a|=0;a=a+0x6D2B79F5|0;let t=Math.imul(a^a>>>15,1|a);t=t+Math.imul(t^t>>>7,61|t)^t;return((t^t>>>14)>>>0)/4294967296};
const pick=(x)=>x[Math.floor(R()*x.length)],bad=[],n={},tr=[];
const read=(d,p)=>p.slice(1).split('/').reduce((o,k)=>{k=k.replace(/~1/g,'/').replace(/~0/g,'~');return k[0]==='@'&&Array.isArray(o)?o.find(x=>x.id===k.slice(1)):o[k]},d);
const txt=(v)=>v===null||(typeof v==='object'&&!Array.isArray(v))?'none':Array.isArray(v)?(v.length?v.map(String).join(' '):'none'):String(v);
const check=(w)=>{
  const d=cmd('plan.get',{name:S.TAKE});
  for(const r of document.querySelectorAll('#inspbody tr[data-path]')){let v;try{v=read(d,r.dataset.path)}catch(_){v=undefined}
    const c=r.querySelector('.ival input,.ival select'),got=c?(c.type==='checkbox'?c.checked:c.value):r.querySelector('.itext').textContent;
    const ok=v!==undefined&&(c?.type==='checkbox'?got===v:c?.type==='number'?Number(got)===v:got===txt(v)); if(!ok){bad.push([w,'cell',r.dataset.path,JSON.stringify(v)?.slice(0,80),String(got).slice(0,80)]);break}}
  const e=cmd('take.edits',{take:S.TAKE}).entries.reverse(),li=[...document.querySelectorAll('#editsl li')];
  if(li.length!==Math.min(50,e.length))bad.push([w,'list length',li.length,e.length]);
  li.forEach((x,i)=>{const q=e[i];if(!q||+x.dataset.rev!==q.rev||x.querySelector('.etext').textContent!==q.text||!!x.querySelector('.eundone')!==!!q.undone)bad.push([w,'entry',x.dataset.rev,q?.rev,q?.undone])});
  if($('editsn').textContent!==String(cmd('take.log',{take:S.TAKE,after:1e9}).rev))bad.push([w,'count']);
};
G.tab('inspector');if($('edits').hidden)$('editsbtn').click();await sl(50);
const cell=()=>{const cs=[...document.querySelectorAll('#inspbody .ival input,#inspbody .ival select')],c=pick(cs),p=c.closest('tr').dataset.path,rev=cmd('take.log',{take:S.TAKE,after:1e9}).rev;
  if(c.type==='checkbox')c.checked=!c.checked;
  else if(c.tagName==='SELECT')c.value=pick([...c.options]).value;
  else if(c.type==='number'){const lo=c.min===''?-5:+c.min,hi=c.max===''?20:+c.max;let v=lo+R()*(hi-lo)*(R()<.15?1.5:1);if(c.step==='1')v=Math.round(v);c.value=String(+v.toFixed(3))}
  else if(R()<.5&&c.list?.options.length)c.value=pick([...c.list.options]).value; else c.value=c.value+(R()<.3?' 1':'');
  c.dispatchEvent(new Event('change',{bubbles:true}));
  const after=cmd('take.log',{take:S.TAKE,after:rev});
  if(after.log.length>1||(after.log.length&&(after.log[0].ops.length!==1||after.log[0].ops[0].path!==p)))bad.push(['cell','ops',p,after.log.length]);
  n[after.log.length?'accepted':'refused or same']=(n[after.log.length?'accepted':'refused or same']||0)+1;return p};
const acts={cell,cell2:cell,cell3:cell,cell4:cell,undo:()=>$('undo').click(),undo2:()=>$('undo').click(),redo:()=>$('redo').click(),loop:()=>$('loop').click(),
 span:()=>{const x=$('loopa');x.value=String(Math.floor(R()*S.SCORE.bars.length));x.dispatchEvent(new Event('change'))},preset:()=>$('tfnext').click(),
 dup:()=>{const l=pick(S.DOC.layers||[]);if(l&&S.DOC.tracks.length<16)G.duplicate(l.id)},rm:()=>{const l=S.DOC.layers||[];if(l.length>1)G.removeLayer(pick(l).id)},move:()=>G.move(pick(S.DOC.tracks).id,R()<.5?1:-1),
 search:()=>{const s=$('inspsearch');s.value=pick(['','level','field','track zzz']);s.dispatchEvent(new Event('input'))},
 take:async()=>{if(R()>.3)return;const o=[...$('take').options].filter(x=>!x.value.startsWith('do.'));$('take').value=pick(o).value;$('take').dispatchEvent(new Event('change'));await sl(500);G.tab('inspector')}};
const t0=performance.now();let k=0;
while(performance.now()-t0<ms&&bad.length<3){const w=pick(Object.keys(acts));let info='';try{info=await acts[w]()||''}catch(e){bad.push([w,'threw',e.message])}
  tr.push(`${w} ${info}`);await sl(0);check(w);k++}
const log=S.SESS.run('take.export',JSON.stringify({take:S.TAKE}));
return {k,n,bad,last:tr.slice(-6),take:S.TAKE,log:JSON.parse(log).log.length?log:null,plan:S.SESS.run('plan.get',JSON.stringify({name:S.TAKE})),score:S.SESS.run('score.build',JSON.stringify({plan:S.TAKE})).length}}"""
def ready(pg):
    for _ in range(240):
        if pg.evaluate("!!(window.__studio&&window.__studio.ready)"): return
        time.sleep(.25)
with sync_playwright() as p:
    b=p.firefox.launch(firefox_user_prefs={"media.volume_scale":"0.0"}); u=f"http://127.0.0.1:{srv.server_address[1]}/studio.html?pack={pack}"
    pg=b.new_page(viewport={"width":1280,"height":860}); perr=[]; pg.on("pageerror",lambda e:perr.append(str(e)[:200])); pg.goto(u); ready(pg)
    r=pg.evaluate(JS,[seed,secs*1000]); print(pack,seed,"steps",r["k"],r["n"],"BAD" if r["bad"] else "ok",r["bad"][:3],r["last"] if r["bad"] else "",perr[:2])
    if r["log"]:
        c=b.new_context(); q=c.new_page(); q.goto(u); ready(q)
        out=q.evaluate(r"""async ([take,log])=>{const {S}=await import('./studio_state.js');const t=document.getElementById('take');if(t.value!==take){t.value=take;t.dispatchEvent(new Event('change'));await new Promise(r=>setTimeout(r,1200))}
          const dt=new DataTransfer();dt.items.add(new File([log],'l.json'));const f=document.getElementById('editsfile');document.getElementById('editsbtn').click();f.files=dt.files;f.dispatchEvent(new Event('change'));await new Promise(r=>setTimeout(r,600));
          document.getElementById('editsreplay').click();return [document.getElementById('editsinfo').textContent,S.SESS.run('plan.get',JSON.stringify({name:take}))]}""",[r["take"],r["log"]])
        print("   replay:",out[0][:160],"SAME" if out[1]==r["plan"] else "DIFFERENT")
    b.close()
sys.exit(1 if r["bad"] or perr or (r["log"] and out[1]!=r["plan"]) else 0)

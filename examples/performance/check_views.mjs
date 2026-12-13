// Run with Node 22+ and an installed Chromium browser. No browser driver or network service.
import {spawn} from 'node:child_process';
import {mkdtemp, mkdir, readFile, writeFile, copyFile, readdir, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';

const [browser, gallery, before, output] = process.argv.slice(2);
if (!output) throw Error('Arguments: browser gallery baseline-mailbox output');
const temp = await mkdtemp(join(tmpdir(), 'bio-report-'));
const profile = join(temp, 'profile');
const edge = spawn(browser, ['--headless','--disable-gpu','--no-first-run','--hide-scrollbars',
  '--remote-debugging-port=0','--user-data-dir='+profile,'about:blank'], {stdio:'ignore'});
const sizes = {desktop:[1280,840],phone:[390,844],print:[794,1123]};
const observations = {};
try {
  let port;
  for (let i=0;i<150 && !port;i++) {
    try { port=(await readFile(join(profile,'DevToolsActivePort'),'utf8')).split(/\s/)[0]; }
    catch { await sleep(100); }
  }
  const pages=await(await fetch('http://127.0.0.1:'+port+'/json/list')).json();
  const socket=new WebSocket(pages.find(p=>p.type==='page').webSocketDebuggerUrl);
  await new Promise((ok,bad)=>{socket.onopen=ok; socket.onerror=bad;});
  let id=0;
  const pending=new Map();
  socket.onmessage=e=>{const r=JSON.parse(e.data);if(pending.has(r.id)){pending.get(r.id)(r);pending.delete(r.id);}};
  async function call(method,params={}) {
    const n=++id;
    const reply=new Promise(ok=>pending.set(n,ok));
    socket.send(JSON.stringify({id:n,method,params}));
    const r=await reply;
    if(r.error) throw Error(JSON.stringify(r.error));
    return r.result;
  }
  await call('Page.enable');
  await mkdir(output,{recursive:true});
  for (const name of ['before',...await readdir(gallery)]) {
    const folder=name==='before'?before:join(gallery,name);
    const local=join(temp,name);
    await mkdir(local);
    for (const f of ['report.html','architecture.svg']) await copyFile(join(folder,f),join(local,f));
    observations[name]={};
    for(const [mode,[width,height]] of Object.entries(sizes)){
      await call('Emulation.setDeviceMetricsOverride',{width,height,deviceScaleFactor:1,mobile:false});
      await call('Emulation.setEmulatedMedia',{media:mode==='print'?'print':'screen'});
      const url=pathToFileURL(join(local,'report.html')).href;
      await call('Page.navigate',{url});
      for(let i=0;i<300;i++){
        const {result}=await call('Runtime.evaluate',{expression:'document.readyState==="complete" && document.URL==='+JSON.stringify(url)});
        if(result.value) break;
        await sleep(50);
      }
      const {result}=await call('Runtime.evaluate',{returnByValue:true,expression:`({
        viewport:innerWidth,page:document.documentElement.scrollWidth,
        headings:document.querySelectorAll('h2').length,
        tables:document.querySelectorAll('table').length,
        diagrams:document.querySelectorAll('svg,img,object').length,
        media:matchMedia('print').matches?'print':'screen'})`});
      observations[name][mode]=result.value;
      if(!result.value?.headings || (name!=='before' && (result.value.page>width+1||result.value.viewport!==width))) throw Error(name+'/'+mode+' '+JSON.stringify(result.value));
      if(name==='before'||name==='serial_mailbox_8bit'){
        const tag=name==='before'?'before':'after';
        const shot=mode==='print'?await call('Page.printToPDF',{preferCSSPageSize:true,printBackground:true}):await call('Page.captureScreenshot',{format:'png'});
        await writeFile(join(output,tag+'-'+mode+(mode==='print'?'.pdf':'.png')),Buffer.from(shot.data,'base64'));
      }
    }
  }
  socket.close();
  await writeFile(join(output,'layout.json'),JSON.stringify(observations,null,2)+'\n');
} finally {
  edge.kill();
  try { await rm(temp,{recursive:true,force:true,maxRetries:4,retryDelay:500}); } catch {}
}

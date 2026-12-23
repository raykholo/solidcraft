// node shot.mjs SITE OUT [x y]: opens a design of the repository in the viewer, picks a body, presses V, two pictures.
import {chromium} from 'playwright-core'; import fs from 'fs';
const [site,out,x,y]=process.argv.slice(2), home=process.env.HOME;
const exe=process.env.CHROME||`${home}/.cache/ms-playwright/chromium-1255/chrome-linux64/chrome`;
const b=await chromium.launch({executablePath:exe,args:['--enable-unsafe-swiftshader','--use-angle=swiftshader','--ignore-gpu-blocklist','--enable-webgl','--no-sandbox']});
const p=await b.newPage({viewport:{width:1100,height:700}}); const log=[]; p.on('console',m=>log.push(m.text().slice(0,160)));
const sc='https://raw.githubusercontent.com/tangency-labs/solidcraft/main/tests/action_matrix/designs/pi-case.sc';
await p.goto(site+'?embed&open='+encodeURIComponent(sc),{timeout:120000});
for(let i=0;i<150&&!log.some(l=>l.includes('Opened'));i++) await p.waitForTimeout(1000);
await p.waitForTimeout(4000); const at=[+(x||640),+(y||330)];
const st=async()=>JSON.stringify(await p.evaluate(async()=>{const j=await window.solidcraft.request('ui.inspect');const f=(o,k)=>{if(!o||typeof o!=='object')return;if(k in o)return o[k];for(const v of Object.values(o)){const r=f(v,k);if(r!==undefined)return r}};return {hidden:f(j,'hidden_bodies'),sel:f(j,'selection')}}));
await p.mouse.move(at[0]-5,at[1]); await p.waitForTimeout(500); await p.mouse.click(...at); await p.waitForTimeout(2500);
await p.screenshot({path:`${out}-selected.png`}); console.log('selected',await st());
await p.keyboard.press('v'); await p.waitForTimeout(3000); await p.screenshot({path:`${out}-v.png`}); console.log('after V',await st()); console.log(log.slice(-3).join(' | ')); await b.close();

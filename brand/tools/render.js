// usage: node render.js jobs.json   jobs: [{src, out, w, h, html?}]
const {chromium}=require('playwright');const fs=require('fs');const path=require('path');
(async()=>{const jobs=JSON.parse(fs.readFileSync(process.argv[2]));const b=await chromium.launch();
for(const j of jobs){const p=await b.newPage({viewport:{width:j.w,height:j.h},deviceScaleFactor:1});
 if(j.html){await p.goto('file://'+path.resolve(j.html));await p.waitForTimeout(400);}
 else{const svg=fs.readFileSync(j.src,'utf8').replace(/width="[\d.]+" height="[\d.]+"/,`width="${j.w}" height="${j.h}"`);
  await p.setContent(`<html><body style="margin:0;background:transparent">${svg}</body></html>`);}
 await p.screenshot({path:j.out,omitBackground:!j.html,clip:{x:0,y:0,width:j.w,height:j.h}});await p.close();}
await b.close();})();

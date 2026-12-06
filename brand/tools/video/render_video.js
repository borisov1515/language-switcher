// Покадровая сборка ролика из HTML-сцены.
//   node render_video.js <сцена.html> <выход.mp4> <ширина> <высота> [--cover файл.png] [--still t файл.png]
// Сцена задаёт window.DURATION (с), window.COVER (момент кадра обложки) и window.seek(t).
// Нужны Playwright (node) и ffmpeg. Звук — тихая дорожка: музыку добавляют на площадке.
const {chromium}=require('playwright');const fs=require('fs');const path=require('path');const {spawn}=require('child_process');
const T=__dirname,B=path.resolve(T,'../..'),FPS=30;
function wordmark(kind){ // вынимаем две половинки «o», чтобы их можно было двигать
 let s=fs.readFileSync(`${B}/logo/typoglot-wordmark-${kind}.svg`,'utf8').replace(/width="[\d.]+" height="[\d.]+"/,'');
 return s.replace(/<path d="([^"]+)" fill="(#[0-9A-Fa-f]+)"\/>/g,(m,d,fill)=>{
  if(fill.toUpperCase()==='#FF5B2E')return `<path class="o-left" d="${d}" fill="${fill}"/>`;
  const subs=d.match(/M[^M]+/g),i=subs.findIndex(x=>/^M191\.1/.test(x));
  if(i<0)throw new Error('не нашёл правую половину «o» в знаке');
  const o=subs.splice(i,1)[0];return `<path d="${subs.join('')}" fill="${fill}"/><path class="o-right" d="${o}" fill="${fill}"/>`})}
(async()=>{const [scene,out,w,h,...rest]=process.argv.slice(2);const W=+w,H=+h;
 let html=fs.readFileSync(path.join(T,scene),'utf8');
 const kind=/<body class="paper"/.test(html)?'color':'inverse';
 html=html.split('{{WORDMARK}}').join(wordmark(kind));
 const tmp=path.join(T,'_'+scene);fs.writeFileSync(tmp,html);
 const b=await chromium.launch();const p=await b.newPage({viewport:{width:W,height:H},deviceScaleFactor:1});
 try{await p.goto('file://'+tmp);await p.evaluate(()=>document.fonts.ready);await p.waitForTimeout(300);
  const dur=await p.evaluate(()=>window.DURATION),cover=await p.evaluate(()=>window.COVER);
  const shot=async t=>{await p.evaluate(t=>window.seek(t),t);return p.screenshot({type:'png',clip:{x:0,y:0,width:W,height:H}})};
  for(let i=0;i<rest.length;i++){
   if(rest[i]==='--cover'){fs.writeFileSync(rest[++i],await shot(cover))}
   if(rest[i]==='--still'){const t=+rest[++i];fs.writeFileSync(rest[++i],await shot(t))}}
  if(out!=='-'){fs.mkdirSync(path.dirname(path.resolve(out)),{recursive:true});
   const ff=spawn('ffmpeg',['-y','-loglevel','error','-f','image2pipe','-framerate',FPS,'-c:v','png','-i','-',
    '-f','lavfi','-i','anullsrc=r=48000:cl=stereo','-shortest',
    '-vf','scale=in_range=full:out_range=tv:out_color_matrix=bt709,format=yuv420p',
    '-c:v','libx264','-preset','slow','-crf','17','-profile:v','high','-r',FPS,
    '-colorspace','bt709','-color_primaries','bt709','-color_trc','bt709',
    '-c:a','aac','-b:a','128k','-movflags','+faststart',out],{stdio:['pipe','inherit','inherit']});
   const done=new Promise((ok,bad)=>ff.on('close',c=>c?bad(new Error('ffmpeg '+c)):ok()));
   const n=Math.round(dur*FPS);
   for(let i=0;i<n;i++){const buf=await shot(i/FPS);if(!ff.stdin.write(buf))await new Promise(r=>ff.stdin.once('drain',r))}
   ff.stdin.end();await done;console.log(out,n,'кадров',dur,'с')}
 }finally{await b.close();fs.unlinkSync(tmp)}})().catch(e=>{console.error(e);process.exit(1)});

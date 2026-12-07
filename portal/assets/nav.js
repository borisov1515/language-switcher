// Навигация портала. Чтобы добавить страницу: добавьте строку в PAGES и создайте файл.
const PAGES=[
 ["index.html","Обзор и статус"],
 ["requirements.html","Требования"],
 ["architecture.html","Архитектура"],
 ["decisions.html","Решения (ADR)"],
 ["context-research.html","Исследование: язык чата"],
 ["testing.html","Тестирование"],
 ["spikes.html","Результаты опытов"],
 ["plan.html","План работ"],
 ["team.html","Агенты и модели"],
 ["lessons.html","Уроки прошлой попытки"],
 ["brand.html","Бренд"],
 ["marketing.html","Маркетинг"],
 ["docs.html","Документация и словарь"],
 ["journal.html","Журнал изменений"]
];
(function(){
 const here=location.pathname.split("/").pop()||"index.html";
 const nav=document.createElement("nav");nav.id="side";
 let h='<div class="brand">Typoglot</div><div class="sub">Портал проекта · локально, без интернета</div>';
 h+='<input id="q" type="search" placeholder="Поиск по странице…">';
 for(const [f,t] of PAGES){h+=`<a href="${f}"${f===here?' class="active"':''}>${t}</a>`}
 h+='<div class="foot">Обновлено: <span id="upd"></span></div>';
 nav.innerHTML=h;document.body.prepend(nav);
 document.getElementById("upd").textContent=document.body.dataset.updated||"";
 const main=document.querySelector("main");const orig=main.innerHTML;
 document.getElementById("q").addEventListener("input",e=>{
  const v=e.target.value.trim();main.innerHTML=orig;if(v.length<2)return;
  const re=new RegExp(v.replace(/[.*+?^${}()|[\]\\]/g,"\\$&"),"gi");
  const w=document.createTreeWalker(main,NodeFilter.SHOW_TEXT);const nodes=[];
  while(w.nextNode())nodes.push(w.currentNode);
  let first=null;
  for(const n of nodes){if(!re.test(n.nodeValue))continue;re.lastIndex=0;
   const s=document.createElement("span");s.innerHTML=n.nodeValue.replace(/[&<>]/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;"}[c])).replace(re,m=>`<mark>${m}</mark>`);
   n.parentNode.replaceChild(s,n);
   const d=s.closest("details");if(d)d.open=true;if(!first)first=s;}
  if(first)first.scrollIntoView({block:"center"});
 });
})();

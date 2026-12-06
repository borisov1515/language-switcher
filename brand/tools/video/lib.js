// Помощники для покадровой отрисовки: всё состояние кадра вычисляется из времени t (секунды).
const clamp=(x,a=0,b=1)=>Math.min(b,Math.max(a,x));
const prog=(t,t0,d)=>clamp((t-t0)/d);
const out3=x=>1-Math.pow(1-clamp(x),3);
// cubic-bezier(0.2, 0, 0, 1) — фирменная кривая движения
function brandEase(x){x=clamp(x);let lo=0,hi=1,u=x;for(let i=0;i<24;i++){u=(lo+hi)/2;const bx=3*(1-u)*(1-u)*u*0.2+3*(1-u)*u*u*0+u*u*u;if(bx<x)lo=u;else hi=u}
 return 3*(1-u)*u*u*1+u*u*u}
const typed=(s,t,t0,dt)=>t<t0?'':s.slice(0,Math.min(s.length,Math.floor((t-t0)/dt)+1));
const $=id=>document.getElementById(id);
const esc=s=>s.replace(/[&<>]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;'}[c]));
function show(el,o,dy=0){el.style.opacity=o;el.style.transform=dy?`translateY(${dy}px)`:''}
// появление с t0 за d секунд и исчезновение к t1; сдвиг снизу на px
function fade(el,t,t0,t1,d=.35,px=18){const a=out3(prog(t,t0,d)),b=t1==null?0:prog(t,t1-d*.7,d*.7);show(el,a*(1-b),(1-a)*px)}
// Движение знака: половинки расщеплённой «o» сходятся за 240 мс, стоят 400 мс, расходятся за 240 мс.
function splitO(t,t0,shift){const a=brandEase(prog(t,t0,.24)),b=brandEase(prog(t,t0+.64,.24)),k=a-b;
 document.querySelectorAll('.o-left').forEach(e=>e.setAttribute('transform',`translate(0 ${shift*k})`));
 document.querySelectorAll('.o-right').forEach(e=>e.setAttribute('transform',`translate(0 ${-shift*k})`))}

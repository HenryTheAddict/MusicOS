export function observeInputModality(){
 const root=document.documentElement;
 const set=(next:'pointer'|'keyboard')=>{root.dataset.inputModality=next;};
 const pointer=()=>set('pointer');
 const keyboard=(event:KeyboardEvent)=>{if(event.key==='Tab'||event.key==='Enter'||event.key.startsWith('Arrow'))set('keyboard');};
 set('pointer');
 document.addEventListener('pointerdown',pointer,true);
 document.addEventListener('keydown',keyboard,true);
 return {dispose:()=>{document.removeEventListener('pointerdown',pointer,true);document.removeEventListener('keydown',keyboard,true);delete root.dataset.inputModality;}};
}

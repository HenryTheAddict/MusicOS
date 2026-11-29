import {fold,near} from './findQuery';
/** Prefer a named release/artist/title over matches inherited from its credits. */
export function searchScore(query:string,title:string){
 const q=fold(query),value=fold(title);
 if(!q)return 0;
 if(value===q)return 0;
 if(value.startsWith(q))return 1;
 const words=value.split(' ');
 if(words.some(word=>word.startsWith(q)))return 2;
 if(value.includes(q))return 3;
 if(q.length>=4&&words.some(word=>near(q,word)))return 4;
 return 5;
}
export function groupMusicResults<T extends {group:string;score:number;title:string}>(items:T[],expanded=false):T[]{
 const order=['Albums','Artists','Songs','Collections','Genres'];
 const groups=order.map(group=>({group,items:items.filter(item=>item.group===group).sort((a,b)=>a.score-b.score||a.title.localeCompare(b.title)).slice(0,expanded?40:group==='Songs'?12:8)})).filter(group=>group.items.length);
 groups.sort((a,b)=>a.items[0].score-b.items[0].score||order.indexOf(a.group)-order.indexOf(b.group));
 return groups.flatMap(group=>group.items);
}
export function highlightParts(text:string,terms:string[]):{text:string;match:boolean}[]{
 if(!text||!terms.length)return [{text,match:false}];
 const escaped=terms.map(t=>t.replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).filter(Boolean);
 if(!escaped.length)return [{text,match:false}];
 const re=new RegExp(`(${escaped.join('|')})`,'gi');
 const parts: {text:string;match:boolean}[]=[];
 let last=0;
 for(const m of text.matchAll(re)){
  const index=m.index??0;
  if(index>last)parts.push({text:text.slice(last,index),match:false});
  if(m[0])parts.push({text:m[0],match:true});
  last=index+m[0].length;
 }
 if(last<text.length)parts.push({text:text.slice(last),match:false});
 return parts.length?parts:[{text,match:false}];
}

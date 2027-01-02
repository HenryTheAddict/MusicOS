import {fold,near} from './findQuery';
/** Prefer a named release/artist/title over matches inherited from its credits. */
export function searchScore(query:string,title:string){
 return foldedScore(fold(query),fold(title));
}
export function foldedScore(q:string,value:string){
 if(!q)return 0;
 if(value===q)return 0;
 if(value.startsWith(q))return 1;
 if(value.includes(` ${q}`))return 2;
 if(value.includes(q))return 3;
 if(q.length>=4&&value.split(' ').some(word=>near(q,word)))return 4;
 return 5;
}
export function rankMusicResults<T extends {score:number;title:string}>(items:T[]):T[]{
 return [...items].sort((a,b)=>a.score-b.score||a.title.localeCompare(b.title));
}
export function groupMusicResults<T extends {group:string;score:number;title:string}>(items:T[]):T[]{
 const order=['Albums','Artists','Songs','Collections','Genres'];
 const groups=order.map(group=>({group,items:rankMusicResults(items.filter(item=>item.group===group)).slice(0,group==='Songs'?12:8)})).filter(group=>group.items.length);
 groups.sort((a,b)=>a.items[0].score-b.items[0].score||order.indexOf(a.group)-order.indexOf(b.group));
 return groups.flatMap(group=>group.items);
}
export function highlightParts(text:string,terms:string[]):{text:string;match:boolean}[]{
 if(!text||!terms.length)return [{text,match:false}];
 const normalize=(value:string)=>value.normalize('NFKD').replace(/\p{M}/gu,'');
 const escaped=terms.map(t=>normalize(t).replace(/[.*+?^${}()|[\]\\]/g,'\\$&')).filter(Boolean);
 if(!escaped.length)return [{text,match:false}];
 const re=new RegExp(`(${escaped.join('|')})`,'gi');
 let normalized='';
 const offsets:{start:number;end:number}[]=[];
 for(const {0:part,index=0} of text.matchAll(/\P{M}\p{M}*|\p{M}+/gu)){
  const value=normalize(part);
  normalized+=value;
  for(let i=0;i<value.length;i++)offsets.push({start:index,end:index+part.length});
 }
 const parts: {text:string;match:boolean}[]=[];
 let last=0;
 for(const m of normalized.matchAll(re)){
  const index=m.index??0,start=Math.max(last,offsets[index].start),end=offsets[index+m[0].length-1].end;
  if(end<=last)continue;
  if(start>last)parts.push({text:text.slice(last,start),match:false});
  parts.push({text:text.slice(start,end),match:true});
  last=end;
 }
 if(last<text.length)parts.push({text:text.slice(last),match:false});
 return parts.length?parts:[{text,match:false}];
}

/** Commands are short and known, so they also match by initials, keywords and small typos. Null means no match. */
export function commandScore(query:string,title:string,keywords:string[]=[]):number|null{
 const q=fold(query),value=fold(title);if(!q)return 0;
 const extra=keywords.map(fold);
 if(value===q||extra.includes(q))return 0;
 if(value.startsWith(q))return 1;
 if(extra.some(word=>word.startsWith(q)))return 2;
 const words=value.split(' '),asked=q.split(' ');
 if(asked.every(part=>words.some(word=>word.startsWith(part))))return 2;
 if(q.length>=2&&words.map(word=>word[0]).join('').startsWith(q))return 3;
 const pool=[...words,...extra.flatMap(word=>word.split(' '))];
 if(asked.every(part=>pool.some(word=>word.startsWith(part))))return 3;
 if(asked.every(part=>pool.some(word=>word.startsWith(part)||part.length>=4&&near(part,word))))return 4;
 return null;
}

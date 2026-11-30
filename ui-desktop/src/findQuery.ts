/** Local, ordered-list matching. No provider requests or playback mutations. */
export type FindRecord={title?:string;artist?:string;album?:string;genre?:string;year?:number;favorited?:boolean;available?:boolean;lossless?:boolean;text?:string};
export const fold=(value:string)=>value.normalize('NFKD').replace(/\p{M}/gu,'').toLocaleLowerCase().replace(/[’']/g,'').replace(/[^\p{L}\p{N}]+/gu,' ').trim().replace(/\s+/g,' ');
export function near(a:string,b:string){
 if(Math.abs(a.length-b.length)>1)return false;
 let i=0,j=0,edits=0;
 while(i<a.length&&j<b.length){if(a[i]===b[j]){i++;j++;continue;}if(++edits>1)return false;if(a[i]===b[j+1]&&a[i+1]===b[j]){i+=2;j+=2;continue;}if(a.length>=b.length)i++;if(b.length>=a.length)j++;}
 return edits+(i<a.length||j<b.length?1:0)<=1;
}
const TOKEN_RE=/(-?)(?:(title|artist|album|genre|year|is):)?(?:"([^"]*)(?:"|$)|(\S+))/gi;
export function includesUnavailableSongs(query:string){
 return [...query.matchAll(TOKEN_RE)].some(([,negative,field,phrase,word])=>
  field?.toLowerCase()==='is'&&(phrase??word).toLowerCase()===(negative?'available':'unavailable'));
}
export function extractHighlightTerms(query:string):string[]{
 const terms:string[]=[];
 for(const match of query.matchAll(TOKEN_RE)){
  const negative=!!match[1],field=match[2]?.toLowerCase(),raw=match[3]??match[4];
  if(negative||field==='is'||field==='year')continue;
  const cleaned=raw.trim();
  if(cleaned.length>=2&&!terms.includes(cleaned))terms.push(cleaned);
 }
 return terms;
}
function matchYear(raw:string,year:number|undefined):boolean{
 if(year===undefined||year<=0)return false;
 const cmp=raw.match(/^(>=|<=|>|<)(\d{4})$/);
 if(cmp){
  const target=Number(cmp[2]);
  return cmp[1]==='>='?year>=target:cmp[1]==='<='?year<=target:cmp[1]==='>'?year>target:year<target;
 }
 const openStart=raw.match(/^-(\d{4})$/);
 if(openStart)return year<=Number(openStart[1]);
 const openEnd=raw.match(/^(\d{4})-$/);
 if(openEnd)return year>=Number(openEnd[1]);
 const range=raw.match(/^(\d{4})(?:-(\d{4}))?$/);
 return !!range&&year>=Number(range[1])&&year<=Number(range[2]??range[1]);
}
export function compileListFind(query:string){
 const tokens=[...query.matchAll(TOKEN_RE)].map(match=>({negative:!!match[1],field:match[2]?.toLowerCase(),raw:match[3]??match[4],phrase:match[3]!==undefined}));
 if(!tokens.length)return (_record:FindRecord)=>true;
 return (record:FindRecord)=>{
  const text=fold([record.title,record.artist,record.album,record.genre,record.year,record.text].filter(value=>value!==undefined).join(' '));
  return tokens.every(token=>{
   let matched=false;
   if(token.field==='is'){
    const flag=token.raw.toLowerCase();
    matched=['liked','favorite','favorited'].includes(flag)?!!record.favorited:flag==='available'?record.available===true:flag==='unavailable'?record.available===false:flag==='lossless'?record.lossless===true:flag==='lossy'?record.lossless===false:false;
   }else if(token.field==='year'){
    matched=matchYear(token.raw,record.year);
   }else{
    const needle=fold(token.raw),haystack=token.field?fold(String(record[token.field as 'title'|'artist'|'album'|'genre']??'')):text;
    matched=!needle||haystack.includes(needle)||(!token.phrase&&needle.length>=4&&haystack.split(' ').some(word=>near(needle,word)));
   }
   return token.negative?!matched:matched;
  });
 };
}

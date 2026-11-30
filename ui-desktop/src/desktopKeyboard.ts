import {isEditing} from './visualizer';

const unavailable='[hidden],[inert],[aria-hidden=true]';
const menu='[role=menu]';

function visible(element:HTMLElement){
 return !element.closest(unavailable)&&element.getClientRects().length>0&&getComputedStyle(element).visibility==='visible';
}

export function playbackSpace(event:KeyboardEvent){
 const target=event.target;
 return event.code==='Space'&&!event.defaultPrevented&&!event.isComposing&&!event.metaKey&&!event.ctrlKey&&!event.altKey
  &&target instanceof Element&&!isEditing(target)
  &&!target.matches('[role=row][aria-selected]')
  &&!target.closest('summary,input[type=checkbox],input[type=radio],input[type=color],input[type=file],[role=listbox],[role=spinbutton],[data-native-space],'+menu)
  &&![...document.querySelectorAll<HTMLElement>(menu)].some(visible);
}

const tabStop='button,input,select,textarea,a[href],summary,[tabindex],[contenteditable]';
const popover='[popover]:popover-open:not([role=menu],[role=tooltip])';

export function containTab(event:KeyboardEvent){
 if(event.key!=='Tab'||event.defaultPrevented||event.metaKey||event.ctrlKey||event.altKey)return;
 const active=document.activeElement;
 if(active?.closest(menu))return;
 const modal=active?.closest<HTMLDialogElement>('dialog:modal')??[...document.querySelectorAll<HTMLDialogElement>('dialog:modal')].at(-1);
 const panel=[...(modal??document).querySelectorAll<HTMLElement>(popover)].filter(visible).at(-1);
 const scope=panel??modal??document.body;
 const stops=[...scope.querySelectorAll<HTMLElement>(tabStop)]
  .filter(element=>!element.matches(':disabled')&&(element.tabIndex>=0||(element.isContentEditable&&!element.hasAttribute('tabindex')))&&visible(element))
  .sort((a,b)=>(a.tabIndex>0?a.tabIndex:Infinity)-(b.tabIndex>0?b.tabIndex:Infinity));
 const first=stops[0],last=stops.at(-1);
 if(!first||!scope.contains(active)||active===scope||active===(event.shiftKey?first:last)){
  event.preventDefault();
  (event.shiftKey?last:first)?.focus();
 }
}

import type {CSSProperties} from 'react';
import {AssetIcon,hasAssetIcon} from '../AssetIcon';
import {readableInk} from '../appearance';
import type {ExtensionIcon as IconValue} from './types';
export default function ExtensionIcon({icon,image,className=''}:{icon:IconValue;image?:string|null;className?:string}){
 if(typeof icon==='string')return image?<img className={`extension-icon ${className}`} src={image} alt="" draggable={false}/>:<span className={`extension-icon ${className}`} aria-hidden="true"><AssetIcon name="Extension"/></span>;
 const ink=readableInk(icon.color);
 return <span className={`extension-icon ${className}`} aria-hidden="true" style={{background:icon.color,color:ink,'--icon-stroke':ink,'--icon-fill':ink,'--icon-surface':icon.color} as CSSProperties}><AssetIcon name={hasAssetIcon(icon.name)?icon.name:'Extension'}/></span>;
}

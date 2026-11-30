import {product} from './product';

export function Wordmark(){
 const split=/^(.*?)(OS)$/.exec(product.name);
 if(!split)return <span className="wordmark">{product.name}</span>;
 return <span className="wordmark"><span className="wordmark-light">{split[1]}</span><span className="wordmark-bold">{split[2]}</span></span>;
}

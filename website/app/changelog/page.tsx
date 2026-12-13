import { library } from '../library';
import { Reader } from '../reader';

export const metadata = { title: 'Changelog — OneTool' };

export default function Changelog() {
  return <Reader guide={library.find(g => g.slug === 'changelog')!}/>;
}

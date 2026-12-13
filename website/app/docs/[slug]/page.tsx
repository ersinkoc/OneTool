import { notFound } from 'next/navigation';
import { library } from '../../library';
import { Reader } from '../../reader';

const guides = library.filter(g => g.slug !== 'changelog');
export const dynamicParams = false;
export function generateStaticParams() {
  return guides.map(({slug}) => ({slug}));
}

type Props = { params: Promise<{ slug: string }> };
async function lookup({ params }: Props) {
  const {slug} = await params;
  return guides.find(g => g.slug === slug) ?? notFound();
}

export async function generateMetadata(props: Props) {
  const guide = await lookup(props);
  return { title: `${guide.title} — OneTool Docs` };
}

export default async function GuidePage(props: Props) {
  return <Reader guide={await lookup(props)}/>;
}

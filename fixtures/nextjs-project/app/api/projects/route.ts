import { NextResponse } from 'next/server';

type Project = {
  id: number;
  name: string;
};

function withWorkspace<T>(handler: (request: Request) => Promise<T>) {
  return async (request: Request) => {
    return handler(request);
  };
}

export const POST = withWorkspace(async (request: Request) => {
  const body = await request.json();

  const project: Project = {
    id: Date.now(),
    name: body.name ?? 'Untitled',
  };

  return NextResponse.json({ project }, { status: 201 });
});

export const OPTIONS = withWorkspace(async () => {
  return NextResponse.json({ methods: ['POST'] });
});

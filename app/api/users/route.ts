import { NextRequest, NextResponse } from 'next/server';

export async function GET() {
  const users = [
    { id: 1, name: 'John Doe' },
    { id: 2, name: 'Jane Smith' }
  ];
  
  return NextResponse.json({ users });
}

export async function POST(request: NextRequest) {
  const body = await request.json();
  
  const newUser = {
    id: Date.now(),
    name: body.name
  };
  
  return NextResponse.json({ user: newUser }, { status: 201 });
} 
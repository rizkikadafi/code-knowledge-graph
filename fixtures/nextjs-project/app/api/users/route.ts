import { NextRequest, NextResponse } from 'next/server';

interface User {
  id: number;
  name: string;
  email: string;
}

const users: User[] = [
  { id: 1, name: 'John Doe', email: 'john@example.com' },
  { id: 2, name: 'Jane Smith', email: 'jane@example.com' }
];

export async function GET() {
  return NextResponse.json({ users });
}

export async function POST(request: NextRequest) {
  const body = await request.json();
  
  const newUser: User = {
    id: Date.now(),
    name: body.name,
    email: body.email
  };
  
  users.push(newUser);
  return NextResponse.json({ user: newUser }, { status: 201 });
}

export async function PUT(request: NextRequest) {
  const body = await request.json();
  const userIndex = users.findIndex(u => u.id === body.id);
  
  if (userIndex === -1) {
    return NextResponse.json({ error: 'User not found' }, { status: 404 });
  }
  
  users[userIndex] = { ...users[userIndex], ...body };
  return NextResponse.json({ user: users[userIndex] });
}

export async function DELETE(request: NextRequest) {
  const { searchParams } = new URL(request.url);
  const id = parseInt(searchParams.get('id') || '0');
  
  const userIndex = users.findIndex(u => u.id === id);
  if (userIndex === -1) {
    return NextResponse.json({ error: 'User not found' }, { status: 404 });
  }
  
  const deletedUser = users.splice(userIndex, 1)[0];
  return NextResponse.json({ user: deletedUser });
}

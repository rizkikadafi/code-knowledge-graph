interface User {
  id: number;
  name: string;
  email: string;
}

const users: User[] = [
  { id: 1, name: 'John Doe', email: 'john@example.com' },
  { id: 2, name: 'Jane Smith', email: 'jane@example.com' }
];

export async function GET(
  request: Request,
  { params }: { params: { id: string } }
) {
  const id = parseInt(params.id);
  const user = users.find(u => u.id === id);
  
  if (!user) {
    return Response.json({ error: 'User not found' }, { status: 404 });
  }
  
  return Response.json({ user });
}

export async function PATCH(
  request: Request,
  { params }: { params: { id: string } }
) {
  const id = parseInt(params.id);
  const body = await request.json();
  
  const userIndex = users.findIndex(u => u.id === id);
  if (userIndex === -1) {
    return Response.json({ error: 'User not found' }, { status: 404 });
  }
  
  users[userIndex] = { ...users[userIndex], ...body };
  return Response.json({ user: users[userIndex] });
}

export async function DELETE(
  request: Request,
  { params }: { params: { id: string } }
) {
  const id = parseInt(params.id);
  const userIndex = users.findIndex(u => u.id === id);
  
  if (userIndex === -1) {
    return Response.json({ error: 'User not found' }, { status: 404 });
  }
  
  const deletedUser = users.splice(userIndex, 1)[0];
  return Response.json({ user: deletedUser });
}

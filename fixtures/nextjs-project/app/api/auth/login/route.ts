interface LoginRequest {
  email: string;
  password: string;
}

interface AuthResponse {
  token: string;
  user: {
    id: number;
    email: string;
    name: string;
  };
}

export async function POST(request: Request) {
  const body: LoginRequest = await request.json();
  
  // Simulate authentication
  if (body.email === 'admin@example.com' && body.password === 'password') {
    const response: AuthResponse = {
      token: generateToken(),
      user: {
        id: 1,
        email: body.email,
        name: 'Admin User'
      }
    };
    
    return Response.json(response);
  }
  
  return Response.json(
    { error: 'Invalid credentials' },
    { status: 401 }
  );
}

function generateToken(): string {
  return Math.random().toString(36).substring(2) + Date.now().toString(36);
} 
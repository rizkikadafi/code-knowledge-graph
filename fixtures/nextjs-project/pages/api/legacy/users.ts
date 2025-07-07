import type { NextApiRequest, NextApiResponse } from 'next';

interface User {
  id: number;
  name: string;
  email: string;
}

const users: User[] = [
  { id: 1, name: 'Legacy User 1', email: 'legacy1@example.com' },
  { id: 2, name: 'Legacy User 2', email: 'legacy2@example.com' }
];

export default function handler(
  req: NextApiRequest,
  res: NextApiResponse
) {
  switch (req.method) {
    case 'GET':
      return res.status(200).json({ users });
      
    case 'POST':
      const newUser: User = {
        id: Date.now(),
        name: req.body.name,
        email: req.body.email
      };
      users.push(newUser);
      return res.status(201).json({ user: newUser });
      
    default:
      res.setHeader('Allow', ['GET', 'POST']);
      return res.status(405).end(`Method ${req.method} Not Allowed`);
  }
} 
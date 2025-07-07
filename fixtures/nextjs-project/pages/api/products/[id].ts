interface Product {
  id: number;
  name: string;
  price: number;
  description: string;
}

const products: Product[] = [
  { id: 1, name: 'Laptop', price: 999.99, description: 'High-performance laptop' },
  { id: 2, name: 'Mouse', price: 29.99, description: 'Wireless mouse' }
];

export default function handler(req: any, res: any) {
  const { id } = req.query;
  const productId = parseInt(id as string);
  
  switch (req.method) {
    case 'GET':
      const product = products.find(p => p.id === productId);
      if (!product) {
        return res.status(404).json({ error: 'Product not found' });
      }
      return res.status(200).json({ product });
      
    case 'PUT':
      const productIndex = products.findIndex(p => p.id === productId);
      if (productIndex === -1) {
        return res.status(404).json({ error: 'Product not found' });
      }
      
      products[productIndex] = { ...products[productIndex], ...req.body };
      return res.status(200).json({ product: products[productIndex] });
      
    case 'DELETE':
      const deleteIndex = products.findIndex(p => p.id === productId);
      if (deleteIndex === -1) {
        return res.status(404).json({ error: 'Product not found' });
      }
      
      const deletedProduct = products.splice(deleteIndex, 1)[0];
      return res.status(200).json({ product: deletedProduct });
      
    default:
      res.setHeader('Allow', ['GET', 'PUT', 'DELETE']);
      return res.status(405).end(`Method ${req.method} Not Allowed`);
  }
} 
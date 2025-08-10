class User
  def initialize(name)
    @name = name
  end
  
  def self.find_by_name(name)
    # Implementation
  end
  
  def save
    puts "Saving user: #{@name}"
  end
end

module Authentication
  def self.authenticate(user)
    user.save if user
  end
end

user = User.new("John")
user.save
User.find_by_name("Jane")
